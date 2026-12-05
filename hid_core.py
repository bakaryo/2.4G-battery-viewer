# -*- coding: utf-8 -*-
"""Windows HID 底层访问层（纯 ctypes，无第三方依赖）。

只用标准库 + ctypes 调 setupapi / hid.dll / kernel32。

设计要点（对应已知的坑）：
- 读句柄和写/控制句柄完全分离；读句柄带 FILE_FLAG_OVERLAPPED + 事件超时，
  永远不会在同一句柄上"阻塞 ReadFile + 并发 WriteFile/IOCTL"。
- 读超时用 CancelIoEx 取消，而不是杀线程。
- 系统独占顶层集合（鼠标/键盘/触摸屏）用 dwDesiredAccess=0 打开，只读属性/Feature。
- 所有 HID 操作串行化，避免并发控制传输。
"""

from __future__ import annotations

import ctypes
import ctypes.wintypes as wt
import sys
import threading
from dataclasses import dataclass, field
from typing import Optional

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
setupapi = ctypes.WinDLL("setupapi", use_last_error=True)
hid = ctypes.WinDLL("hid", use_last_error=True)

INVALID_HANDLE_VALUE = ctypes.c_void_p(-1).value

# ---------------------------------------------------------------- 基础类型

ULONG_PTR = ctypes.c_size_t
GENERIC_READ = 0x80000000
GENERIC_WRITE = 0x40000000
FILE_SHARE_READ = 0x00000001
FILE_SHARE_WRITE = 0x00000002
OPEN_EXISTING = 3
FILE_FLAG_OVERLAPPED = 0x40000000
ERROR_IO_PENDING = 997
ERROR_OPERATION_ABORTED = 995
ERROR_ACCESS_DENIED = 5
WAIT_OBJECT_0 = 0
WAIT_TIMEOUT = 258

DIGCF_PRESENT = 0x00000002
DIGCF_DEVICEINTERFACE = 0x00000010

SPDRP_DEVICEDESC = 0x00000000
SPDRP_HARDWAREID = 0x00000001
SPDRP_MFG = 0x0000000B
SPDRP_FRIENDLYNAME = 0x0000000C
SPDRP_LOCATION_INFORMATION = 0x0000000D
SPDRP_PHYSICAL_DEVICE_OBJECT_NAME = 0x0000000E


class GUID(ctypes.Structure):
    _fields_ = [
        ("Data1", wt.DWORD),
        ("Data2", wt.WORD),
        ("Data3", wt.WORD),
        ("Data4", ctypes.c_ubyte * 8),
    ]

    @classmethod
    def parse(cls, text: str) -> "GUID":
        """GUID 字符串解析：必须 split('-', 3)，最后一节里还有连字符。"""
        a, b, c, rest = text.strip("{}").split("-", 3)
        d = rest.replace("-", "")
        if len(d) != 16:
            raise ValueError("bad guid: %s" % text)
        g = cls()
        g.Data1 = int(a, 16)
        g.Data2 = int(b, 16)
        g.Data3 = int(c, 16)
        for i in range(8):
            g.Data4[i] = int(d[i * 2:i * 2 + 2], 16)
        return g

    def __str__(self) -> str:
        d4 = bytes(self.Data4)
        tail = d4.hex()
        return "{%08X-%04X-%04X-%s-%s}" % (
            self.Data1, self.Data2, self.Data3, tail[:4], tail[4:],
        )


GUID_DEVINTERFACE_HID = GUID.parse("4D1E55B2-F16F-11CF-88CB-001111000030")

# HIDP_CAPS
class HIDP_CAPS(ctypes.Structure):
    _fields_ = [
        ("Usage", wt.USHORT),
        ("UsagePage", wt.USHORT),
        ("InputReportByteLength", wt.USHORT),
        ("OutputReportByteLength", wt.USHORT),
        ("FeatureReportByteLength", wt.USHORT),
        ("Reserved", wt.USHORT * 17),
        ("NumberLinkCollectionNodes", wt.USHORT),
        ("NumberInputButtonCaps", wt.USHORT),
        ("NumberInputValueCaps", wt.USHORT),
        ("NumberInputDataIndices", wt.USHORT),
        ("NumberOutputButtonCaps", wt.USHORT),
        ("NumberOutputValueCaps", wt.USHORT),
        ("NumberOutputDataIndices", wt.USHORT),
        ("NumberFeatureButtonCaps", wt.USHORT),
        ("NumberFeatureValueCaps", wt.USHORT),
        ("NumberFeatureDataIndices", wt.USHORT),
    ]


class HIDD_ATTRIBUTES(ctypes.Structure):
    _fields_ = [
        ("Size", wt.ULONG),
        ("VendorID", wt.USHORT),
        ("ProductID", wt.USHORT),
        ("VersionNumber", wt.USHORT),
    ]


class SP_DEVICE_INTERFACE_DATA(ctypes.Structure):
    _fields_ = [
        ("cbSize", wt.DWORD),
        ("InterfaceClassGuid", GUID),
        ("Flags", wt.DWORD),
        ("Reserved", ULONG_PTR),
    ]


class SP_DEVINFO_DATA(ctypes.Structure):
    _fields_ = [
        ("cbSize", wt.DWORD),
        ("ClassGuid", GUID),
        ("DevInst", wt.DWORD),
        ("Reserved", ULONG_PTR),
    ]


class SP_DEVICE_INTERFACE_DETAIL_DATA_W(ctypes.Structure):
    _fields_ = [
        ("cbSize", wt.DWORD),
        ("DevicePath", wt.WCHAR * 1),
    ]


class OVERLAPPED(ctypes.Structure):
    _fields_ = [
        ("Internal", ULONG_PTR),
        ("InternalHigh", ULONG_PTR),
        ("Offset", wt.DWORD),
        ("OffsetHigh", wt.DWORD),
        ("hEvent", wt.HANDLE),
    ]


class SECURITY_ATTRIBUTES(ctypes.Structure):
    _fields_ = [
        ("nLength", wt.DWORD),
        ("lpSecurityDescriptor", ctypes.c_void_p),
        ("bInheritHandle", wt.BOOL),
    ]


# HidP_GetValueCaps 用的结构。字段必须与 hidpi.h 完全一致（含 BOOLEAN 对齐）。
class HIDP_VALUE_CAPS_UNION(ctypes.Union):
    class _Range(ctypes.Structure):
        _fields_ = [
            ("UsageMin", wt.USHORT), ("UsageMax", wt.USHORT),
            ("StringMin", wt.USHORT), ("StringMax", wt.USHORT),
            ("DesignatorMin", wt.USHORT), ("DesignatorMax", wt.USHORT),
            ("DataIndexMin", wt.USHORT), ("DataIndexMax", wt.USHORT),
        ]

    class _NotRange(ctypes.Structure):
        _fields_ = [
            ("Usage", wt.USHORT), ("Reserved1", wt.USHORT),
            ("StringIndex", wt.USHORT), ("Reserved2", wt.USHORT),
            ("DesignatorIndex", wt.USHORT), ("Reserved3", wt.USHORT),
            ("DataIndex", wt.USHORT), ("Reserved4", wt.USHORT),
        ]

    _fields_ = [("Range", _Range), ("NotRange", _NotRange)]


class HIDP_VALUE_CAPS(ctypes.Structure):
    _fields_ = [
        ("UsagePage", wt.USHORT),
        ("ReportID", ctypes.c_ubyte),
        ("IsAlias", ctypes.c_ubyte),
        ("BitField", wt.USHORT),
        ("LinkCollection", wt.USHORT),
        ("LinkUsage", wt.USHORT),
        ("LinkUsagePage", wt.USHORT),
        ("IsRange", ctypes.c_ubyte),
        ("IsStringRange", ctypes.c_ubyte),
        ("IsDesignatorRange", ctypes.c_ubyte),
        ("IsAbsolute", ctypes.c_ubyte),
        ("HasNull", ctypes.c_ubyte),
        ("Reserved", ctypes.c_ubyte),
        ("BitSize", wt.USHORT),
        ("ReportCount", wt.USHORT),
        ("Reserved2", wt.USHORT * 5),
        ("UnitsExp", wt.ULONG),
        ("Units", wt.ULONG),
        ("LogicalMin", wt.LONG),
        ("LogicalMax", wt.LONG),
        ("PhysicalMin", wt.LONG),
        ("PhysicalMax", wt.LONG),
        ("u", HIDP_VALUE_CAPS_UNION),
    ]


HIDP_STATUS_SUCCESS = 0x00110000
HIDP_STATUS_BUFFER_TOO_SMALL = 0xC0110007
HidP_Input = 0
HidP_Output = 1
HidP_Feature = 2


# ---------------------------------------------------------------- API 原型

setupapi.SetupDiGetClassDevsW.argtypes = [ctypes.POINTER(GUID), wt.LPCWSTR, wt.HWND, wt.DWORD]
setupapi.SetupDiGetClassDevsW.restype = ctypes.c_void_p

setupapi.SetupDiEnumDeviceInterfaces.argtypes = [
    ctypes.c_void_p, ctypes.c_void_p, ctypes.POINTER(GUID), wt.DWORD,
    ctypes.POINTER(SP_DEVICE_INTERFACE_DATA),
]
setupapi.SetupDiEnumDeviceInterfaces.restype = wt.BOOL

setupapi.SetupDiGetDeviceInterfaceDetailW.argtypes = [
    ctypes.c_void_p, ctypes.POINTER(SP_DEVICE_INTERFACE_DATA),
    ctypes.c_void_p, wt.DWORD, ctypes.POINTER(wt.DWORD),
    ctypes.POINTER(SP_DEVINFO_DATA),
]
setupapi.SetupDiGetDeviceInterfaceDetailW.restype = wt.BOOL

setupapi.SetupDiGetDeviceInstanceIdW.argtypes = [
    ctypes.c_void_p, ctypes.POINTER(SP_DEVINFO_DATA), wt.LPWSTR, wt.DWORD,
    ctypes.POINTER(wt.DWORD),
]
setupapi.SetupDiGetDeviceInstanceIdW.restype = wt.BOOL

setupapi.SetupDiGetDeviceRegistryPropertyW.argtypes = [
    ctypes.c_void_p, ctypes.POINTER(SP_DEVINFO_DATA), wt.DWORD,
    ctypes.POINTER(wt.DWORD), ctypes.c_void_p, wt.DWORD,
    ctypes.POINTER(wt.DWORD),
]
setupapi.SetupDiGetDeviceRegistryPropertyW.restype = wt.BOOL

setupapi.SetupDiDestroyDeviceInfoList.argtypes = [ctypes.c_void_p]
setupapi.SetupDiDestroyDeviceInfoList.restype = wt.BOOL

kernel32.CreateFileW.argtypes = [
    wt.LPCWSTR, wt.DWORD, wt.DWORD, ctypes.POINTER(SECURITY_ATTRIBUTES),
    wt.DWORD, wt.DWORD, wt.HANDLE,
]
kernel32.CreateFileW.restype = wt.HANDLE

kernel32.CloseHandle.argtypes = [wt.HANDLE]
kernel32.CloseHandle.restype = wt.BOOL

kernel32.CreateEventW.argtypes = [ctypes.POINTER(SECURITY_ATTRIBUTES), wt.BOOL, wt.BOOL, wt.LPCWSTR]
kernel32.CreateEventW.restype = wt.HANDLE

kernel32.WaitForSingleObject.argtypes = [wt.HANDLE, wt.DWORD]
kernel32.WaitForSingleObject.restype = wt.DWORD

kernel32.ReadFile.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.DWORD, ctypes.POINTER(wt.DWORD), ctypes.POINTER(OVERLAPPED)]
kernel32.ReadFile.restype = wt.BOOL

kernel32.WriteFile.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.DWORD, ctypes.POINTER(wt.DWORD), ctypes.POINTER(OVERLAPPED)]
kernel32.WriteFile.restype = wt.BOOL

kernel32.GetOverlappedResult.argtypes = [wt.HANDLE, ctypes.POINTER(OVERLAPPED), ctypes.POINTER(wt.DWORD), wt.BOOL]
kernel32.GetOverlappedResult.restype = wt.BOOL

kernel32.CancelIoEx.argtypes = [wt.HANDLE, ctypes.POINTER(OVERLAPPED)]
kernel32.CancelIoEx.restype = wt.BOOL

kernel32.ResetEvent.argtypes = [wt.HANDLE]
kernel32.ResetEvent.restype = wt.BOOL

hid.HidD_GetAttributes.argtypes = [wt.HANDLE, ctypes.POINTER(HIDD_ATTRIBUTES)]
hid.HidD_GetAttributes.restype = wt.BOOL

hid.HidD_GetProductString.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.ULONG]
hid.HidD_GetProductString.restype = wt.BOOL

hid.HidD_GetManufacturerString.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.ULONG]
hid.HidD_GetManufacturerString.restype = wt.BOOL

hid.HidD_GetSerialNumberString.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.ULONG]
hid.HidD_GetSerialNumberString.restype = wt.BOOL

hid.HidD_GetPreparsedData.argtypes = [wt.HANDLE, ctypes.POINTER(ctypes.c_void_p)]
hid.HidD_GetPreparsedData.restype = wt.BOOL

hid.HidD_FreePreparsedData.argtypes = [ctypes.c_void_p]
hid.HidD_FreePreparsedData.restype = wt.BOOL

hid.HidP_GetCaps.argtypes = [ctypes.c_void_p, ctypes.POINTER(HIDP_CAPS)]
hid.HidP_GetCaps.restype = wt.LONG

hid.HidD_GetFeature.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.ULONG]
hid.HidD_GetFeature.restype = wt.BOOL

hid.HidD_SetFeature.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.ULONG]
hid.HidD_SetFeature.restype = wt.BOOL

hid.HidD_GetInputReport.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.ULONG]
hid.HidD_GetInputReport.restype = wt.BOOL

hid.HidD_SetOutputReport.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.ULONG]
hid.HidD_SetOutputReport.restype = wt.BOOL

hid.HidD_GetNumInputBuffers.argtypes = [wt.HANDLE, ctypes.POINTER(wt.ULONG)]
hid.HidD_GetNumInputBuffers.restype = wt.BOOL

hid.HidD_SetNumInputBuffers.argtypes = [wt.HANDLE, wt.ULONG]
hid.HidD_SetNumInputBuffers.restype = wt.BOOL

hid.HidP_GetValueCaps.argtypes = [
    ctypes.c_int, ctypes.POINTER(HIDP_VALUE_CAPS), ctypes.POINTER(wt.USHORT), ctypes.c_void_p,
]
hid.HidP_GetValueCaps.restype = wt.LONG

kernel32.DeviceIoControl.argtypes = [
    wt.HANDLE, wt.DWORD, ctypes.c_void_p, wt.DWORD, ctypes.c_void_p, wt.DWORD,
    ctypes.POINTER(wt.DWORD), ctypes.c_void_p,
]
kernel32.DeviceIoControl.restype = wt.BOOL

IOCTL_HID_GET_REPORT_DESCRIPTOR = 0x000B0000
IOCTL_HID_GET_DEVICE_DESCRIPTOR = 0x000B0002


# ---------------------------------------------------------------- 辅助

def _decode_wide(buf) -> str:
    try:
        return ctypes.wstring_at(ctypes.addressof(buf)).strip("\x00").strip()
    except Exception:
        return ""


def _hid_string(getter, handle) -> str:
    buf = ctypes.create_unicode_buffer(512)
    try:
        if getter(handle, ctypes.addressof(buf), ctypes.sizeof(buf)):
            return buf.value.strip()
    except Exception:
        pass
    return ""


@dataclass
class HidDevice:
    path: str
    vendor_id: int = 0
    product_id: int = 0
    version: int = 0
    manufacturer: str = ""
    product: str = ""
    serial: str = ""
    usage_page: int = 0
    usage: int = 0
    input_len: int = 0
    output_len: int = 0
    feature_len: int = 0
    instance_id: str = ""
    friendly_name: str = ""
    device_desc: str = ""
    _caps_ok: bool = field(default=False, repr=False)

    @property
    def vid_pid(self) -> str:
        return "%04X:%04X" % (self.vendor_id, self.product_id)

    @property
    def is_vendor_defined(self) -> bool:
        return self.usage_page >= 0xFF00 or (0xFF00 <= self.usage_page <= 0xFFFF)

    @property
    def is_system_exclusive(self) -> bool:
        """鼠标/键盘/笔/触摸屏等系统独占顶层集合。"""
        if self.usage_page == 0x01 and self.usage in (0x02, 0x06, 0x01, 0x04, 0x08):
            return True
        return False

    def summary(self) -> str:
        return "%s %s | usage %04X:%04X | in/out/feat=%d/%d/%d | %s" % (
            self.vid_pid, self.product or self.friendly_name, self.usage_page,
            self.usage, self.input_len, self.output_len, self.feature_len,
            self.instance_id,
        )


def _get_property(dev_info_ptr, devinfo: SP_DEVINFO_DATA, prop: int) -> str:
    regtype = wt.DWORD()
    buf = ctypes.create_unicode_buffer(1024)
    ok = setupapi.SetupDiGetDeviceRegistryPropertyW(
        dev_info_ptr, ctypes.byref(devinfo), prop, ctypes.byref(regtype),
        ctypes.addressof(buf), ctypes.sizeof(buf), None,
    )
    if not ok:
        return ""
    return buf.value.strip()


def enumerate_hid() -> list[HidDevice]:
    """枚举当前系统所有 HID 接口（一个物理设备可能有多个 interface/collection）。"""
    devices: list[HidDevice] = []
    dev_info = setupapi.SetupDiGetClassDevsW(
        ctypes.byref(GUID_DEVINTERFACE_HID), None, None,
        DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
    )
    if dev_info == INVALID_HANDLE_VALUE or not dev_info:
        raise OSError(ctypes.get_last_error(), "SetupDiGetClassDevsW failed")
    try:
        index = 0
        class _IfData(ctypes.Structure):
            pass

        iface = SP_DEVICE_INTERFACE_DATA()
        iface.cbSize = ctypes.sizeof(SP_DEVICE_INTERFACE_DATA)
        while setupapi.SetupDiEnumDeviceInterfaces(
            dev_info, None, ctypes.byref(GUID_DEVINTERFACE_HID), index, ctypes.byref(iface)
        ):
            index += 1
            devinfo = SP_DEVINFO_DATA()
            devinfo.cbSize = ctypes.sizeof(SP_DEVINFO_DATA)
            required = wt.DWORD()
            # 第一次拿需要的缓冲区大小
            setupapi.SetupDiGetDeviceInterfaceDetailW(
                dev_info, ctypes.byref(iface), None, 0, ctypes.byref(required),
                ctypes.byref(devinfo),
            )
            if required.value <= 0:
                continue
            buf = ctypes.create_string_buffer(max(required.value, 2048))
            detail = ctypes.cast(buf, ctypes.POINTER(SP_DEVICE_INTERFACE_DETAIL_DATA_W))
            # x64: 结构体大小 8；字符串从 offsetof(DevicePath) 开始
            detail.contents.cbSize = 8 if ctypes.sizeof(ctypes.c_void_p) == 8 else 6
            if not setupapi.SetupDiGetDeviceInterfaceDetailW(
                dev_info, ctypes.byref(iface), buf, ctypes.sizeof(buf),
                ctypes.byref(required), ctypes.byref(devinfo),
            ):
                continue
            path = ctypes.wstring_at(ctypes.addressof(detail.contents) + SP_DEVICE_INTERFACE_DETAIL_DATA_W.DevicePath.offset)

            dev = HidDevice(path=path)
            dev.friendly_name = _get_property(dev_info, devinfo, SPDRP_FRIENDLYNAME)
            dev.device_desc = _get_property(dev_info, devinfo, SPDRP_DEVICEDESC)

            inst = ctypes.create_unicode_buffer(512)
            if setupapi.SetupDiGetDeviceInstanceIdW(
                dev_info, ctypes.byref(devinfo), inst, ctypes.sizeof(inst), None
            ):
                dev.instance_id = inst.value

            handle = _open_path(path, 0, overlapped=False)
            if not handle:
                # 连 0 权限都打不开就只记录路径
                devices.append(dev)
                continue
            try:
                attrs = HIDD_ATTRIBUTES()
                attrs.Size = ctypes.sizeof(HIDD_ATTRIBUTES)
                if hid.HidD_GetAttributes(handle, ctypes.byref(attrs)):
                    dev.vendor_id = attrs.VendorID
                    dev.product_id = attrs.ProductID
                    dev.version = attrs.VersionNumber
                dev.manufacturer = _hid_string(hid.HidD_GetManufacturerString, handle)
                dev.product = _hid_string(hid.HidD_GetProductString, handle)
                dev.serial = _hid_string(hid.HidD_GetSerialNumberString, handle)
                preparsed = ctypes.c_void_p()
                if hid.HidD_GetPreparsedData(handle, ctypes.byref(preparsed)) and preparsed:
                    try:
                        caps = HIDP_CAPS()
                        if hid.HidP_GetCaps(preparsed, ctypes.byref(caps)) == 0x00110000:  # HIDP_STATUS_SUCCESS
                            dev.usage = caps.Usage
                            dev.usage_page = caps.UsagePage
                            dev.input_len = caps.InputReportByteLength
                            dev.output_len = caps.OutputReportByteLength
                            dev.feature_len = caps.FeatureReportByteLength
                            dev._caps_ok = True
                    finally:
                        hid.HidD_FreePreparsedData(preparsed)
            finally:
                kernel32.CloseHandle(handle)
            devices.append(dev)
    finally:
        setupapi.SetupDiDestroyDeviceInfoList(dev_info)
    return devices


def _open_path(path: str, access: int = 0, overlapped: bool = False) -> Optional[int]:
    flags = FILE_FLAG_OVERLAPPED if overlapped else 0
    handle = kernel32.CreateFileW(
        path, access, FILE_SHARE_READ | FILE_SHARE_WRITE, None,
        OPEN_EXISTING, flags, None,
    )
    if handle == INVALID_HANDLE_VALUE or not handle:
        return None
    return int(handle)


# ---------------------------------------------------------------- 连接

class HidError(Exception):
    pass


class HidConnection:
    """一个 HID 接口的连接。

    控制句柄用于 HidD_* / WriteFile，读句柄独立且 overlapped，两者绝不混用。
    """

    def __init__(self, path: str, debug: bool = False):
        self.path = path
        self.debug = debug
        self._control = 0
        self._read = 0
        self._lock = threading.RLock()
        self._caps: Optional[HIDP_CAPS] = None
        self._event = 0
        self._ov = OVERLAPPED()
        self._open()

    # -- 打开/关闭 --------------------------------------------------
    def _open(self) -> None:
        access = GENERIC_READ | GENERIC_WRITE
        h = kernel32.CreateFileW(
            self.path, access, FILE_SHARE_READ | FILE_SHARE_WRITE, None,
            OPEN_EXISTING, 0, None,
        )
        if h == INVALID_HANDLE_VALUE or not h:
            err = ctypes.get_last_error()
            if err == ERROR_ACCESS_DENIED:
                # 系统独占集合：0 权限只读属性和 Feature Report
                h = kernel32.CreateFileW(
                    self.path, 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None,
                    OPEN_EXISTING, 0, None,
                )
                if h == INVALID_HANDLE_VALUE or not h:
                    raise HidError("open failed (access denied): %s" % self.path)
            else:
                raise HidError("open failed (%d): %s" % (err, self.path))
        self._control = int(h)
        # 读句柄独立打开，overlapped
        rh = kernel32.CreateFileW(
            self.path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, None,
            OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None,
        )
        if rh == INVALID_HANDLE_VALUE or not rh:
            # 某些独占集合不允许第二个读句柄，退化：读写同一个控制句柄（但绝不并发）
            self._read = 0
        else:
            self._read = int(rh)
        self._event = int(kernel32.CreateEventW(None, True, False, None) or 0)
        self._ov.hEvent = self._event
        self._caps = self._read_caps(self._control)

    @staticmethod
    def _read_caps(handle: int) -> Optional[HIDP_CAPS]:
        preparsed = ctypes.c_void_p()
        if hid.HidD_GetPreparsedData(handle, ctypes.byref(preparsed)) and preparsed:
            try:
                caps = HIDP_CAPS()
                if hid.HidP_GetCaps(preparsed, ctypes.byref(caps)) == 0x00110000:
                    return caps
            finally:
                hid.HidD_FreePreparsedData(preparsed)
        return None

    @property
    def caps(self) -> Optional[HIDP_CAPS]:
        return self._caps

    @property
    def input_len(self) -> int:
        return self._caps.InputReportByteLength if self._caps else 0

    @property
    def output_len(self) -> int:
        return self._caps.OutputReportByteLength if self._caps else 0

    @property
    def feature_len(self) -> int:
        return self._caps.FeatureReportByteLength if self._caps else 0

    def close(self) -> None:
        with self._lock:
            if self._read:
                try:
                    kernel32.CancelIoEx(self._read, None)
                except Exception:
                    pass
                kernel32.CloseHandle(self._read)
                self._read = 0
            if self._control:
                kernel32.CloseHandle(self._control)
                self._control = 0
            if self._event:
                kernel32.CloseHandle(self._event)
                self._event = 0

    def __enter__(self) -> "HidConnection":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    # -- Feature Report --------------------------------------------
    def get_feature(self, report_id: int, length: Optional[int] = None) -> Optional[bytes]:
        """读取 Feature Report。返回含 report id 的完整字节串；失败返回 None。"""
        with self._lock:
            if not self._control:
                return None
            size = length or self.feature_len
            if size <= 0:
                return None
            buf = ctypes.create_string_buffer(max(size, 2))
            buf[0] = bytes([report_id])
            ok = hid.HidD_GetFeature(self._control, ctypes.addressof(buf), size)
            if not ok:
                return None
            return bytes(buf.raw[:size])

    def set_feature(self, data: bytes) -> bool:
        with self._lock:
            if not self._control or not data:
                return False
            buf = ctypes.create_string_buffer(bytes(data), len(data))
            return bool(hid.HidD_SetFeature(self._control, ctypes.addressof(buf), len(data)))

    # -- 描述符 / 字段能力 ----------------------------------------
    def report_descriptor(self) -> Optional[bytes]:
        """通过 IOCTL_HID_GET_REPORT_DESCRIPTOR 拿原始报告描述符。"""
        with self._lock:
            if not self._control:
                return None
            buf = ctypes.create_string_buffer(4096)
            ret = wt.DWORD(0)
            ok = kernel32.DeviceIoControl(
                self._control, IOCTL_HID_GET_REPORT_DESCRIPTOR, None, 0,
                ctypes.addressof(buf), ctypes.sizeof(buf), ctypes.byref(ret), None,
            )
            if not ok:
                return None
            return bytes(buf.raw[:ret.value])

    def value_caps(self, report_type: int = HidP_Input) -> list[dict]:
        """枚举 Value Caps（字段级信息），供调试版展示。"""
        with self._lock:
            if not self._control:
                return []
            preparsed = ctypes.c_void_p()
            if not hid.HidD_GetPreparsedData(self._control, ctypes.byref(preparsed)) or not preparsed:
                return []
            try:
                length = wt.USHORT(0)
                hid.HidP_GetValueCaps(report_type, None, ctypes.byref(length), preparsed)
                if not length.value:
                    return []
                arr = (HIDP_VALUE_CAPS * length.value)()
                status = hid.HidP_GetValueCaps(report_type, arr, ctypes.byref(length), preparsed)
                if status != HIDP_STATUS_SUCCESS:
                    return []
                out = []
                for i in range(length.value):
                    c = arr[i]
                    usage = (c.u.NotRange.Usage if not c.IsRange
                             else c.u.Range.UsageMin)
                    usage_max = (c.u.NotRange.Usage if not c.IsRange
                                 else c.u.Range.UsageMax)
                    out.append({
                        "report_type": report_type,
                        "report_id": int(c.ReportID),
                        "usage_page": int(c.UsagePage),
                        "usage": int(usage),
                        "usage_max": int(usage_max),
                        "bit_size": int(c.BitSize),
                        "report_count": int(c.ReportCount),
                        "logical_min": int(c.LogicalMin),
                        "logical_max": int(c.LogicalMax),
                        "link_collection": int(c.LinkCollection),
                    })
                return out
            finally:
                hid.HidD_FreePreparsedData(preparsed)

    def get_input_report(self, length: Optional[int] = None) -> Optional[bytes]:
        """同步读取一个 Input Report（HidD_GetInputReport，Win8+）。"""
        with self._lock:
            if not self._control:
                return None
            size = length or self.input_len
            if size <= 0:
                return None
            buf = ctypes.create_string_buffer(size)
            if not hid.HidD_GetInputReport(self._control, ctypes.addressof(buf), size):
                return None
            return bytes(buf.raw[:size])

    # -- 输出报告（写） --------------------------------------------
    def write_output(self, data: bytes, length: Optional[int] = None) -> bool:
        """用 WriteFile 发送 Output Report（data[0] 为 report id）。"""
        with self._lock:
            if not self._control or not data:
                return False
            size = length or len(data)
            buf = ctypes.create_string_buffer(bytes(data), size)
            written = wt.DWORD(0)
            ok = kernel32.WriteFile(
                self._control, ctypes.addressof(buf), size, ctypes.byref(written), None
            )
            if not ok:
                if self.debug:
                    print("[hid] WriteFile failed: err=%d len=%d" % (ctypes.get_last_error(), size),
                          file=sys.stderr, flush=True)
                return False
            return written.value == size

    def set_output_report(self, data: bytes) -> bool:
        with self._lock:
            if not self._control or not data:
                return False
            buf = ctypes.create_string_buffer(bytes(data), len(data))
            return bool(hid.HidD_SetOutputReport(self._control, ctypes.addressof(buf), len(data)))

    # -- 输入报告（异步读） ----------------------------------------
    def read_input(self, timeout_ms: int = 600, length: Optional[int] = None) -> Optional[bytes]:
        """在独立 overlapped 读句柄上读一个 Input Report，超时返回 None。

        禁止在控制句柄上做阻塞 ReadFile。超时用 CancelIoEx 取消这次 IO。
        """
        with self._lock:
            handle = self._read or self._control
            if not handle:
                return None
            size = length or max(self.input_len, 64)
            if size <= 0:
                return None
            if not self._event:
                return None
            kernel32.ResetEvent(self._event)
            self._ov.Internal = 0
            self._ov.InternalHigh = 0
            self._ov.Offset = 0
            self._ov.OffsetHigh = 0
            self._ov.hEvent = self._event
            buf = ctypes.create_string_buffer(size)
            nread = wt.DWORD(0)
            ok = kernel32.ReadFile(
                handle, ctypes.addressof(buf), size, ctypes.byref(nread),
                ctypes.byref(self._ov),
            )
            if not ok:
                err = ctypes.get_last_error()
                if err != ERROR_IO_PENDING:
                    if self.debug:
                        print("[hid] ReadFile failed: err=%d" % err, file=sys.stderr, flush=True)
                    return None
            rc = kernel32.WaitForSingleObject(self._event, timeout_ms)
            if rc == WAIT_OBJECT_0:
                done = wt.DWORD(0)
                if kernel32.GetOverlappedResult(handle, ctypes.byref(self._ov), ctypes.byref(done), False):
                    if done.value:
                        return bytes(buf.raw[:done.value])
                return None
            # 超时：取消挂起的 IO，等待它真正结束再返回，避免句柄复用时的竞态
            kernel32.CancelIoEx(handle, ctypes.byref(self._ov))
            kernel32.WaitForSingleObject(self._event, 1000)
            done = wt.DWORD(0)
            kernel32.GetOverlappedResult(handle, ctypes.byref(self._ov), ctypes.byref(done), False)
            return None


def open_device(dev: HidDevice, debug: bool = False) -> HidConnection:
    return HidConnection(dev.path, debug=debug)


def find_battery_collections(devices: list[HidDevice]) -> list[HidDevice]:
    """找 usage page 0x06 (Generic Device Controls) 下的 Battery Strength。"""
    out = []
    for d in devices:
        if d.usage_page == 0x06 and d.usage in (0x20, 0x21, 0x22):
            out.append(d)
    return out


if __name__ == "__main__":
    # 快速自检：列出所有 HID 接口
    for i, d in enumerate(enumerate_hid()):
        print("%2d  %s" % (i, d.summary()))
        if d.manufacturer or d.product or d.serial:
            print("      mfg=%r product=%r serial=%r friendly=%r" % (
                d.manufacturer, d.product, d.serial, d.friendly_name))