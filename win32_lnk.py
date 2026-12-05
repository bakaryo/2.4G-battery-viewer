# -*- coding: utf-8 -*-
"""纯 ctypes 创建/读取 Windows 快捷方式（.lnk）。

CoCreateInstance(CLSID_ShellLink) -> IShellLinkW
  -> QueryInterface(IPersistFile) -> Load()/Save()
vtable 下标全部按 Windows SDK 顺序硬编码：
  IShellLinkW: SetArguments=11, SetDescription=7, SetWorkingDirectory=9,
               SetIconLocation=17, SetPath=20, GetPath=3, GetArguments=10,
               GetWorkingDirectory=8
  IPersistFile: Load=5, Save=6
GUID 字符串用 split("-", 3) 解析（最后一节内部还有连字符）。
"""

from __future__ import annotations

import ctypes
import ctypes.wintypes as wt
import os

ole32 = ctypes.WinDLL("ole32", use_last_error=True)

HRESULT = ctypes.c_long
S_OK = 0
CLSCTX_INPROC_SERVER = 0x1
COINIT_APARTMENTTHREADED = 0x2
RPC_E_CHANGED_MODE = 0x80010106
STGM_READ = 0


class GUID(ctypes.Structure):
    _fields_ = [
        ("Data1", wt.DWORD), ("Data2", wt.WORD), ("Data3", wt.WORD),
        ("Data4", ctypes.c_ubyte * 8),
    ]

    @classmethod
    def parse(cls, text: str) -> "GUID":
        """必须 split('-', 3)，最后一节里还有连字符。"""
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


CLSID_ShellLink = GUID.parse("00021401-0000-0000-C000-000000000046")
IID_IShellLinkW = GUID.parse("000214F9-0000-0000-C000-000000000046")
IID_IPersistFile = GUID.parse("0000010B-0000-0000-C000-000000000046")
IID_IPropertyStore = GUID.parse("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99")

# PKEY_AppUserModel_ID = {9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, 5
VT_LPWSTR = 31


class PROPERTYKEY(ctypes.Structure):
    _fields_ = [("fmtid", GUID), ("pid", wt.DWORD)]


class _PROPVARIANT_UNION(ctypes.Union):
    _fields_ = [
        ("pwszVal", wt.LPWSTR),
        ("ullVal", ctypes.c_ulonglong),
        ("pad", ctypes.c_byte * 16),
    ]


class PROPVARIANT(ctypes.Structure):
    _fields_ = [
        ("vt", wt.USHORT),
        ("wReserved1", wt.USHORT),
        ("wReserved2", wt.USHORT),
        ("wReserved3", wt.USHORT),
        ("u", _PROPVARIANT_UNION),
    ]


PKEY_AppUserModel_ID = PROPERTYKEY(
    GUID.parse("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"), 5)


def _set_app_user_model_id(shell_ptr: int, aumid: str) -> bool:
    """给 IShellLink 设置 System.AppUserModel.ID（通知/任务栏身份需要）。"""
    store = _query(shell_ptr, IID_IPropertyStore)
    if not store:
        return False
    try:
        var = PROPVARIANT()
        ctypes.memset(ctypes.byref(var), 0, ctypes.sizeof(var))
        var.vt = VT_LPWSTR
        var.u.pwszVal = aumid
        hr = _method(store, 6, HRESULT, ctypes.POINTER(PROPERTYKEY),
                     ctypes.POINTER(PROPVARIANT))(
            ctypes.byref(PKEY_AppUserModel_ID), ctypes.byref(var))
        if hr != S_OK:
            return False
        return _method(store, 7, HRESULT)() == S_OK  # Commit
    finally:
        _release(store)

ole32.CoInitializeEx.argtypes = [ctypes.c_void_p, wt.DWORD]
ole32.CoInitializeEx.restype = HRESULT
ole32.CoUninitialize.argtypes = []
ole32.CoUninitialize.restype = None
ole32.CoCreateInstance.argtypes = [
    ctypes.POINTER(GUID), ctypes.c_void_p, wt.DWORD,
    ctypes.POINTER(GUID), ctypes.POINTER(ctypes.c_void_p),
]
ole32.CoCreateInstance.restype = HRESULT


class _ComApartment:
    def __enter__(self):
        self.hr = ole32.CoInitializeEx(None, COINIT_APARTMENTTHREADED)
        self.owned = self.hr not in (RPC_E_CHANGED_MODE,)
        return self

    def __exit__(self, *exc):
        if self.owned:
            ole32.CoUninitialize()


def _method(ptr: int, index: int, restype, *argtypes):
    """返回绑定到接口指针 ptr 的第 index 个 vtable 方法。"""
    vtable = ctypes.cast(ptr, ctypes.POINTER(ctypes.c_void_p))[0]
    fn_addr = ctypes.cast(vtable, ctypes.POINTER(ctypes.c_void_p))[index]
    prototype = ctypes.WINFUNCTYPE(restype, ctypes.c_void_p, *argtypes)
    fn = prototype(fn_addr)

    def bound(*args):
        return fn(ptr, *args)

    return bound


def _release(ptr) -> None:
    ptr = int(ptr or 0)
    if ptr:
        try:
            _method(ptr, 2, ctypes.c_ulong)()  # Release
        except Exception:
            pass


def _query(ptr: int, iid: GUID) -> int:
    out = ctypes.c_void_p()
    hr = _method(ptr, 0, HRESULT, ctypes.POINTER(GUID),
                 ctypes.POINTER(ctypes.c_void_p))(ctypes.byref(iid), ctypes.byref(out))
    if hr != S_OK or not out.value:
        return 0
    return out.value


def create_shortcut(lnk_path: str, target: str, arguments: str = "",
                    working_dir: str = "", description: str = "",
                    icon_path: str = "", aumid: str = "") -> None:
    """创建/覆盖一个 .lnk（纯 ctypes COM）。失败抛 OSError。"""
    with _ComApartment():
        p_shell = ctypes.c_void_p()
        try:
            hr = ole32.CoCreateInstance(
                ctypes.byref(CLSID_ShellLink), None, CLSCTX_INPROC_SERVER,
                ctypes.byref(IID_IShellLinkW), ctypes.byref(p_shell),
            )
            if hr != S_OK or not p_shell:
                raise OSError("CoCreateInstance(CLSID_ShellLink) failed: 0x%08X" %
                              (hr & 0xFFFFFFFF))
            shell = p_shell.value
            hr = _method(shell, 20, HRESULT, wt.LPCWSTR)(target)
            if hr != S_OK:
                raise OSError("IShellLink::SetPath failed: 0x%08X" % (hr & 0xFFFFFFFF))
            if arguments:
                _method(shell, 11, HRESULT, wt.LPCWSTR)(arguments)
            if working_dir:
                _method(shell, 9, HRESULT, wt.LPCWSTR)(working_dir)
            if description:
                _method(shell, 7, HRESULT, wt.LPCWSTR)(description)
            if icon_path:
                _method(shell, 17, HRESULT, wt.LPCWSTR, ctypes.c_int)(icon_path, 0)
            if aumid:
                _set_app_user_model_id(shell, aumid)

            persist = _query(shell, IID_IPersistFile)
            if not persist:
                raise OSError("QueryInterface(IPersistFile) failed")
            try:
                os.makedirs(os.path.dirname(os.path.abspath(lnk_path)), exist_ok=True)
                hr = _method(persist, 6, HRESULT, wt.LPCWSTR, wt.BOOL)(lnk_path, True)
                if hr != S_OK:
                    raise OSError("IPersistFile::Save failed: 0x%08X" %
                                  (hr & 0xFFFFFFFF))
            finally:
                _release(persist)
        finally:
            _release(p_shell.value if p_shell else 0)


def read_shortcut(lnk_path: str) -> dict:
    """读取 .lnk 的 target / arguments / working_dir。失败返回空 dict。"""
    if not os.path.isfile(lnk_path):
        return {}
    with _ComApartment():
        p_shell = ctypes.c_void_p()
        try:
            hr = ole32.CoCreateInstance(
                ctypes.byref(CLSID_ShellLink), None, CLSCTX_INPROC_SERVER,
                ctypes.byref(IID_IShellLinkW), ctypes.byref(p_shell),
            )
            if hr != S_OK or not p_shell:
                return {}
            shell = p_shell.value
            persist = _query(shell, IID_IPersistFile)
            if not persist:
                return {}
            try:
                hr = _method(persist, 5, HRESULT, wt.LPCWSTR, wt.DWORD)(lnk_path, STGM_READ)
                if hr != S_OK:
                    return {}
                path_buf = ctypes.create_unicode_buffer(1024)
                args_buf = ctypes.create_unicode_buffer(1024)
                wd_buf = ctypes.create_unicode_buffer(1024)
                _method(shell, 3, HRESULT, wt.LPWSTR, ctypes.c_int,
                        ctypes.c_void_p, wt.DWORD)(path_buf, len(path_buf), None, 0)
                _method(shell, 10, HRESULT, wt.LPWSTR, ctypes.c_int)(
                    args_buf, len(args_buf))
                _method(shell, 8, HRESULT, wt.LPWSTR, ctypes.c_int)(
                    wd_buf, len(wd_buf))
                return {
                    "target": path_buf.value,
                    "arguments": args_buf.value,
                    "workingDir": wd_buf.value,
                }
            finally:
                _release(persist)
        finally:
            _release(p_shell.value if p_shell else 0)


if __name__ == "__main__":
    import tempfile
    tmp = os.path.join(tempfile.gettempdir(), "dsh_lnk_test.lnk")
    create_shortcut(tmp, r"C:\Windows\System32\notepad.exe", "a b",
                    r"C:\Windows", "test shortcut", r"C:\Windows\System32\notepad.exe")
    print(read_shortcut(tmp))
    os.remove(tmp)