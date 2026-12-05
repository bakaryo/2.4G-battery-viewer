# -*- coding: utf-8 -*-
"""设备电量协议层：把底层 HID 字节流翻译成 Reading。

已实测支持：
- Logitech G PRO X SUPERLIGHT 2 SE（Lightspeed 接收器 046D:C547）
  HID++ 2.0（long report 0x11），feature 0x1004 UNIFIED_BATTERY fn1 -> 百分比
  （应答 r[4]=电量，r[5] 低 2 位 0=放电/1=充电/2=充满，据此填 charging）
- VK75（2.4G 接收器 05AC:024F，厂商接口 FF60:0061）
  33 字节私有报文：report id 0x00 + cmd 0x20 + ... + 校验和，电量在应答第 4 字节
  （充电状态未知，charging 保持 null）
"""

from __future__ import annotations

import json
import os
import sys
import time
from dataclasses import dataclass, field
from typing import Optional

import hid_core as hc

MOUSE_KEY = "mouse"
KEYBOARD_KEY = "keyboard"

# Logitech 电压 -> 百分比 的经验曲线（0x1000 回退用）
_VOLTAGE_CURVE = [
    (4186, 100), (4067, 90), (3989, 80), (3922, 70), (3859, 60),
    (3801, 50), (3747, 40), (3695, 30), (3644, 20), (3594, 10), (3500, 0),
]


@dataclass
class Reading:
    key: str
    name: str
    percent: Optional[int] = None
    charging: Optional[bool] = None
    source: str = ""
    connected: bool = False
    error: str = ""
    raw: str = ""
    stale: bool = False
    updated_at: float = field(default_factory=time.time)
    kind: str = "mouse"
    extra: dict = field(default_factory=dict)

    def to_dict(self) -> dict:
        return {
            "key": self.key,
            "kind": self.kind,
            "name": self.name,
            "percent": self.percent,
            "charging": self.charging,
            "source": self.source,
            "connected": self.connected,
            "stale": self.stale,
            "error": self.error,
            "raw": self.raw,
            "updatedAt": int(self.updated_at * 1000),
        }


def _hex(data: bytes) -> str:
    return " ".join("%02X" % b for b in data)


def _debug(debug: bool, msg: str) -> None:
    """调试信息只写 stderr：--service 时 stdout 必须只有 JSON 行。"""
    if not debug:
        return
    try:
        print(msg, file=sys.stderr, flush=True)
    except Exception:
        pass


# ---------------------------------------------------------------- Logitech

class LogitechHidpp:
    """HID++ 2.0 over the 20-byte (long) vendor collection."""

    NAME = "Logitech G PRO X SUPERLIGHT 2 SE"
    FEATURE_UNIFIED_BATTERY = 0x1004
    FEATURE_BATTERY_VOLTAGE = 0x1000

    # 跨刷新缓存：接口路径 -> (device_index, battery_feature_index)
    _cache: dict[str, tuple[int, int]] = {}

    def __init__(self, dev: hc.HidDevice, debug: bool = False):
        self.dev = dev
        self.debug = debug
        self.conn: Optional[hc.HidConnection] = None
        self.device_index = 0
        self.battery_feature = 0
        self._swid = 0

    @staticmethod
    def find_interface(devices: Optional[list[hc.HidDevice]] = None) -> Optional[hc.HidDevice]:
        devices = devices if devices is not None else hc.enumerate_hid()
        candidates = [
            d for d in devices
            if d.vendor_id == 0x046D and d.usage_page == 0xFF00
            and d.output_len >= 20 and d.input_len >= 20
        ]
        if not candidates:
            candidates = [
                d for d in devices
                if d.vendor_id == 0x046D and d.usage_page == 0xFF00 and d.output_len > 0
            ]
        if not candidates:
            return None
        return max(candidates, key=lambda d: (d.output_len, d.usage))

    def _next_swid(self) -> int:
        self._swid = (self._swid % 14) + 1
        return self._swid

    def request(self, dev_idx: int, feature_idx: int, func: int,
                params: bytes = b"", timeout: float = 0.6) -> Optional[bytes]:
        if not self.conn:
            return None
        swid = self._next_swid()
        frame = bytearray(20)
        frame[0] = 0x11
        frame[1] = dev_idx & 0xFF
        frame[2] = feature_idx & 0xFF
        frame[3] = ((func & 0x0F) << 4) | swid
        for i, b in enumerate(params[:16]):
            frame[4 + i] = b
        if not self.conn.write_output(bytes(frame), 20):
            return None
        deadline = time.time() + timeout
        while time.time() < deadline:
            remain_ms = max(20, int((deadline - time.time()) * 1000))
            r = self.conn.read_input(remain_ms, 20)
            if not r:
                continue
            if len(r) >= 4 and r[0] in (0x10, 0x11) and r[1] == dev_idx \
                    and (r[3] & 0x0F) == swid:
                return r
        return None

    def get_feature(self, dev_idx: int, feature_id: int, timeout: float = 0.6) -> int:
        r = self.request(dev_idx, 0x00, 0x00,
                         bytes([(feature_id >> 8) & 0xFF, feature_id & 0xFF, 0]),
                         timeout=timeout)
        if not r or r[2] != 0x00 or len(r) < 5:
            return 0
        return r[4]

    def _discover(self, rounds: int = 2) -> bool:
        key = self.dev.path
        cached = self._cache.get(key)
        if cached:
            self.device_index, self.battery_feature = cached
            return True

        # 快速路径：Lightspeed 接收器的配对设备通常在索引 1。
        # 鼠标刚休眠时前几次请求可能没有回应，多敲几次把它叫醒。
        for _ in range(6):
            feature_idx = self.get_feature(1, self.FEATURE_UNIFIED_BATTERY, timeout=0.25)
            if feature_idx:
                self.device_index = 1
                self.battery_feature = feature_idx
                self._cache[key] = (1, feature_idx)
                _debug(self.debug, "[hidpp] found idx=1 feature 0x1004=%02X" % feature_idx)
                return True
            time.sleep(0.05)

        # 慢速兜底：扫描其他配对槽位
        for _ in range(max(1, rounds)):
            for idx in range(2, 7):
                feature_idx = self.get_feature(idx, self.FEATURE_UNIFIED_BATTERY, timeout=0.22)
                if feature_idx:
                    self.device_index = idx
                    self.battery_feature = feature_idx
                    self._cache[key] = (idx, feature_idx)
                    _debug(self.debug, "[hidpp] found idx=%d feature 0x1004=%02X" %
                           (idx, feature_idx))
                    return True
        for idx in range(1, 7):
            feature_idx = self.get_feature(idx, self.FEATURE_BATTERY_VOLTAGE, timeout=0.2)
            if feature_idx:
                self.device_index = idx
                self.battery_feature = -feature_idx
                self._cache[key] = (idx, -feature_idx)
                _debug(self.debug, "[hidpp] found idx=%d feature 0x1000=%02X" %
                       (idx, feature_idx))
                return True
        return False

    def read(self) -> Reading:
        reading = Reading(key=MOUSE_KEY, kind="mouse", name=self.NAME,
                          source="Logitech HID++ 2.0 · 0x1004")
        try:
            self.conn = hc.HidConnection(self.dev.path, debug=self.debug)
            if not self._discover():
                reading.error = "接收器无响应（鼠标可能休眠或未连接）"
                return reading
            reading.connected = True
            idx = self.device_index
            feature = self.battery_feature
            if feature < 0:
                fi = -feature
                r = self.request(idx, fi, 0x00)
                if not r or len(r) < 7:
                    reading.error = "读取电压失败"
                    return reading
                mv = (r[4] << 8) | r[5]
                reading.percent = _voltage_to_percent(mv)
                reading.raw = "voltage=%dmV" % mv
                reading.source = "Logitech HID++ 2.0 · 0x1000 电压估算"
                return reading

            r = None
            for attempt in range(3):
                r = self.request(idx, feature, 0x01, timeout=0.55)
                if r:
                    break
                time.sleep(0.12)
            if not r or len(r) < 5:
                # 缓存可能失效（休眠/换接收器），重新发现一次再试
                self._cache.pop(self.dev.path, None)
                if self._discover(rounds=3):
                    idx = self.device_index
                    if self.battery_feature > 0:
                        for attempt in range(3):
                            r = self.request(idx, self.battery_feature, 0x01, timeout=0.55)
                            if r:
                                break
                            time.sleep(0.12)
            if not r or len(r) < 5:
                reading.error = "读取电量失败（鼠标可能休眠）"
                return reading
            pct = r[4]
            if not 0 <= pct <= 100:
                reading.error = "电量数据异常（%d）" % pct
                return reading
            reading.percent = pct
            reading.raw = _hex(r[:8])
            reading.charging = _parse_hidpp_charging(r)
            _debug(self.debug, "[hidpp] report=%s charging=%r" %
                   (reading.raw, reading.charging))
            return reading
        except hc.HidError as e:
            reading.error = "打开 HID 失败：%s" % e
            return reading
        except Exception as e:
            reading.error = "读取失败：%r" % (e,)
            return reading
        finally:
            if self.conn:
                self.conn.close()
                self.conn = None


def _parse_hidpp_charging(report: Optional[bytes]) -> Optional[bool]:
    """解析 HID++ 2.0 0x1004 getBatteryReport 的充电状态。

    常见布局：r[4] = 电量百分比，r[5] 低 2 位 = 状态：
      0 = 放电（未充电）→ False；1 = 充电中 → True；2 = 充满（在外部供电上）→ True；
      3 / 应答过短 → None（未知，不瞎报）。
    VK75 私有协议未知，保持 None。
    """
    if not report or len(report) < 6:
        return None
    status = report[5] & 0x03
    if status == 0:
        return False
    if status in (1, 2):
        return True
    return None


def _voltage_to_percent(mv: int) -> int:
    if mv >= _VOLTAGE_CURVE[0][0]:
        return 100
    if mv <= _VOLTAGE_CURVE[-1][0]:
        return 0
    for (v_hi, p_hi), (v_lo, p_lo) in zip(_VOLTAGE_CURVE, _VOLTAGE_CURVE[1:]):
        if v_lo <= mv <= v_hi:
            span = v_hi - v_lo
            if span <= 0:
                return p_hi
            return int(round(p_lo + (mv - v_lo) * (p_hi - p_lo) / span))
    return 0


# ---------------------------------------------------------------- VK75

class Vk75:
    """VK75 2.4G 接收器私有协议（FF60:0061，33 字节，report id 0x00）。"""

    NAME = "Valkyrie VK75"
    CMD_BATTERY = 0x20
    REPORT_LEN = 33

    def __init__(self, dev: hc.HidDevice, debug: bool = False):
        self.dev = dev
        self.debug = debug
        self.conn: Optional[hc.HidConnection] = None

    @staticmethod
    def find_interface(devices: Optional[list[hc.HidDevice]] = None) -> Optional[hc.HidDevice]:
        devices = devices if devices is not None else hc.enumerate_hid()
        for d in devices:
            if d.usage_page == 0xFF60 and d.usage == 0x61 \
                    and d.input_len == 33 and d.output_len == 33:
                return d
        return None

    def _query(self, cmd: int, payload: bytes = b"", timeout: float = 0.8) -> Optional[bytes]:
        if not self.conn:
            return None
        data = bytearray(32)
        data[0] = cmd
        for i, b in enumerate(payload[:30]):
            data[1 + i] = b
        data[31] = sum(data[:31]) & 0xFF
        if not self.conn.write_output(bytes([0x00]) + bytes(data), self.REPORT_LEN):
            return None
        deadline = time.time() + timeout
        while time.time() < deadline:
            remain_ms = max(20, int((deadline - time.time()) * 1000))
            r = self.conn.read_input(remain_ms, self.REPORT_LEN)
            if not r or len(r) != self.REPORT_LEN:
                continue
            if r[0] != 0x00 or r[1] != cmd:
                continue
            if r[32] != (sum(r[1:32]) & 0xFF):
                _debug(self.debug, "[vk75] checksum mismatch: %s" % _hex(r))
                continue
            return r
        return None

    def read(self) -> Reading:
        reading = Reading(key=KEYBOARD_KEY, kind="keyboard", name=self.NAME,
                          source="2.4G 私有协议 · cmd 0x20")
        try:
            self.conn = hc.HidConnection(self.dev.path, debug=self.debug)
            r = None
            # 键盘空闲时接收器偶尔第一次不回包；短重试几次，不阻塞界面线程。
            for attempt in range(3):
                r = self._query(self.CMD_BATTERY, timeout=1.0)
                if r:
                    break
                if attempt < 2:
                    time.sleep(0.2)
            if not r:
                reading.error = "接收器无响应（键盘可能休眠或未连接）"
                return reading
            pct = r[4]
            if not 0 <= pct <= 100:
                reading.error = "电量数据异常（0x%02X）" % pct
                reading.raw = _hex(r)
                return reading
            reading.connected = True
            reading.percent = pct
            reading.raw = _hex(r)
            return reading
        except hc.HidError as e:
            reading.error = "打开 HID 失败：%s" % e
            return reading
        except Exception as e:
            reading.error = "读取失败：%r" % (e,)
            return reading
        finally:
            if self.conn:
                self.conn.close()
                self.conn = None


# ---------------------------------------------------------------- 自定义标定

def profiles_path() -> str:
    # 放在项目目录内：部分受管环境（Microsoft Store 版 Python）无法写 AppData。
    root = os.path.dirname(os.path.abspath(__file__))
    return os.path.join(root, "data", "profiles.json")


def load_profiles() -> list[dict]:
    path = profiles_path()
    try:
        with open(path, "r", encoding="utf-8") as f:
            data = json.load(f)
        if isinstance(data, list):
            return [p for p in data if isinstance(p, dict)]
    except FileNotFoundError:
        pass
    except Exception:
        pass
    return []


def save_profiles(profiles: list[dict]) -> None:
    path = profiles_path()
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(profiles, f, ensure_ascii=False, indent=2)
    os.replace(tmp, path)


def match_profile(profile: dict, dev: hc.HidDevice) -> bool:
    m = profile.get("match") or {}
    checks = [
        ("vendor_id", dev.vendor_id), ("product_id", dev.product_id),
        ("usage_page", dev.usage_page), ("usage", dev.usage),
    ]
    for key, value in checks:
        if m.get(key) is not None and int(m[key]) != value:
            return False
    return m.get("vendor_id") is not None


def read_custom_profile(profile: dict, dev: hc.HidDevice, debug: bool = False) -> Reading:
    name = str(profile.get("name") or "自定义设备")
    reading = Reading(key="custom:" + name, kind="custom", name=name,
                      source="手动标定 · " + str(profile.get("method") or "feature"))
    try:
        with hc.HidConnection(dev.path, debug=debug) as conn:
            method = profile.get("method", "feature")
            if method == "feature":
                report_id = int(profile.get("report_id", 0))
                offset = int(profile.get("offset", 0))
                size = int(profile.get("size", 1))
                scale = float(profile.get("scale", 1.0))
                data = conn.get_feature(report_id)
                if not data:
                    reading.error = "Feature Report 0x%02X 无数据" % report_id
                    return reading
                if offset + size > len(data):
                    reading.error = "偏移超出报告长度"
                    return reading
                raw = int.from_bytes(data[offset:offset + size], "little")
                percent = int(round(raw * scale))
                reading.raw = _hex(data)
            else:
                payload_hex = str(profile.get("payload_hex") or "").replace(",", " ").split()
                payload = bytes(int(x, 16) for x in payload_hex if x.strip())
                if not payload:
                    reading.error = "未配置发送报文"
                    return reading
                out_len = conn.output_len or len(payload)
                if len(payload) < out_len:
                    payload = payload + bytes(out_len - len(payload))
                conn.write_output(payload, out_len)
                resp = conn.read_input(int(profile.get("timeout_ms", 800)))
                if not resp:
                    reading.error = "命令无应答"
                    return reading
                offset = int(profile.get("offset", 4))
                size = int(profile.get("size", 1))
                scale = float(profile.get("scale", 1.0))
                if offset + size > len(resp):
                    reading.error = "应答过短"
                    return reading
                raw = int.from_bytes(resp[offset:offset + size], "little")
                percent = int(round(raw * scale))
                reading.raw = _hex(resp)
            if not 0 <= percent <= 100:
                reading.error = "标定结果超出 0-100（%s）" % percent
                return reading
            reading.connected = True
            reading.percent = percent
            return reading
    except Exception as e:
        reading.error = "读取失败：%r" % (e,)
        return reading


# ---------------------------------------------------------------- 统一入口

def _mouse_reading(devices: list, debug: bool) -> Reading:
    try:
        mouse_dev = LogitechHidpp.find_interface(devices)
        if not mouse_dev:
            return Reading(key=MOUSE_KEY, kind="mouse", name=LogitechHidpp.NAME,
                           error="未找到 Logitech 接收器")
        return LogitechHidpp(mouse_dev, debug=debug).read()
    except Exception as e:
        return Reading(key=MOUSE_KEY, kind="mouse", name=LogitechHidpp.NAME,
                       error="读取失败：%r" % (e,))


def _keyboard_reading(devices: list, debug: bool) -> Reading:
    try:
        kb_dev = Vk75.find_interface(devices)
        if not kb_dev:
            return Reading(key=KEYBOARD_KEY, kind="keyboard", name=Vk75.NAME,
                           error="未找到 VK75 接收器")
        return Vk75(kb_dev, debug=debug).read()
    except Exception as e:
        return Reading(key=KEYBOARD_KEY, kind="keyboard", name=Vk75.NAME,
                       error="读取失败：%r" % (e,))


def _custom_readings(devices: list, used: set, debug: bool) -> list[Reading]:
    out: list[Reading] = []
    try:
        profiles = load_profiles()
    except Exception:
        return out
    for profile in profiles:
        try:
            name = str(profile.get("name") or "自定义设备")
            for dev in devices:
                if not match_profile(profile, dev):
                    continue
                reading = read_custom_profile(profile, dev, debug=debug)
                if reading.key not in used:
                    out.append(reading)
                    used.add(reading.key)
                break
        except Exception as e:
            name = str((profile or {}).get("name") or "自定义设备")
            key = "custom:" + name
            if key not in used:
                out.append(Reading(key=key, kind="custom", name=name,
                                   error="读取失败：%r" % (e,)))
                used.add(key)
    return out


def read_all(debug: bool = False, include_custom: bool = True) -> list[Reading]:
    """读全部设备，顺序稳定：mouse、keyboard、自定义 profiles。

    单台设备/枚举的异常都在这里转成 Reading.error，绝不向上抛。
    """
    try:
        devices = hc.enumerate_hid()
    except Exception as e:
        err = "HID 枚举失败：%r" % (e,)
        return [
            Reading(key=MOUSE_KEY, kind="mouse", name=LogitechHidpp.NAME,
                    error=err),
            Reading(key=KEYBOARD_KEY, kind="keyboard", name=Vk75.NAME,
                    error=err),
        ]

    readings: list[Reading] = [
        _mouse_reading(devices, debug),
        _keyboard_reading(devices, debug),
    ]
    if include_custom:
        used = {r.key for r in readings}
        readings.extend(_custom_readings(devices, used, debug))
    return readings


def probe_devices() -> list[dict]:
    out = []
    for i, d in enumerate(hc.enumerate_hid()):
        item = {
            "index": i,
            "path": d.path,
            "vendorId": d.vendor_id,
            "productId": d.product_id,
            "version": d.version,
            "manufacturer": d.manufacturer,
            "product": d.product,
            "serial": d.serial,
            "usagePage": d.usage_page,
            "usage": d.usage,
            "inputLen": d.input_len,
            "outputLen": d.output_len,
            "featureLen": d.feature_len,
            "instanceId": d.instance_id,
        }
        try:
            with hc.HidConnection(d.path) as conn:
                item["caps"] = {
                    "input": conn.value_caps(hc.HidP_Input),
                    "output": conn.value_caps(hc.HidP_Output),
                    "feature": conn.value_caps(hc.HidP_Feature),
                }
                desc = conn.report_descriptor()
                if desc:
                    item["reportDescriptor"] = _hex(desc[:256])
        except Exception as e:
            item["openError"] = repr(e)
        out.append(item)
    return out