#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Wireless Battery —— Python 侧：HID 读取、JSON 服务、调试命令、开机自启与桌面快捷方式。

零第三方依赖（标准库 + ctypes）。Rust 外壳通过 stdin/stdout 的 JSON-lines 协议驱动本服务。

常用：
  python my_devices.py --once               只读一次，打印鼠标/键盘电量
  python my_devices.py --json               只读一次，输出 DEVICE JSON 数组
  python my_devices.py --service --interval 30 --priority normal --exe-path <exe>
  python my_devices.py --list               列出所有 HID 接口
  python my_devices.py --autostart status   查看「启动」文件夹真实状态
  python my_devices.py --install-shortcuts  创建桌面「Wireless Battery.lnk」→ exe

服务协议（stdout 每行一个 JSON，紧凑 UTF-8）：
  {"type":"ready","version":"2.0.0","data":STATE}
  {"type":"state","data":STATE}
  {"type":"response","id":<原样>,"ok":true,"data":...}
  {"type":"response","id":<原样>,"ok":false,"error":"..."}
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import queue
import sys
import threading
import time
import traceback

APP_NAME = "Wireless Battery"
VERSION = "2.1.0"
DEFAULT_INTERVAL = 30
MIN_INTERVAL = 1
MAX_INTERVAL = 1800

import hid_core as hc
import protocols
import win32_autostart
import win32_links


# ---------------------------------------------------------------- 输出工具

def _setup_console() -> None:
    """控制台用 UTF-8，中文不乱码。"""
    try:
        kernel32 = ctypes.WinDLL("kernel32")
        kernel32.SetConsoleOutputCP(65001)
        kernel32.SetConsoleCP(65001)
    except Exception:
        pass
    for stream in (sys.stdout, sys.stderr):
        try:
            stream.reconfigure(encoding="utf-8", errors="replace")
        except Exception:
            pass


def _json_line(obj) -> str:
    return json.dumps(obj, ensure_ascii=False, separators=(",", ":"))


def _hex(data: bytes) -> str:
    return " ".join("%02X" % b for b in data)


def _clamp_interval(seconds) -> int:
    try:
        value = int(seconds)
    except (TypeError, ValueError):
        value = DEFAULT_INTERVAL
    return max(MIN_INTERVAL, min(MAX_INTERVAL, value))


# ---------------------------------------------------------------- 进程优先级

_PRIORITY_CLASS = {
    "idle": 0x00000040,          # IDLE_PRIORITY_CLASS
    "below_normal": 0x00004000,  # BELOW_NORMAL_PRIORITY_CLASS
    "normal": 0x00000020,        # NORMAL_PRIORITY_CLASS
}
# 上述三档以外的请求一律钳到 normal（外壳不允许把读 HID 的服务提权）。
_PRIORITY_CLAMP = {
    "above_normal": "normal",
    "high": "normal",
    "realtime": "normal",
}
_PRIORITY_VALUE_NAME = {v: k for k, v in _PRIORITY_CLASS.items()}
_PRIORITY_EXTRA_VALUE_NAME = {
    0x00000080: "high",
    0x00008000: "above_normal",
    0x00000100: "realtime",
}

_kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
_kernel32.GetCurrentProcess.restype = ctypes.c_void_p
_kernel32.SetPriorityClass.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
_kernel32.SetPriorityClass.restype = ctypes.c_int
_kernel32.GetPriorityClass.argtypes = [ctypes.c_void_p]
_kernel32.GetPriorityClass.restype = ctypes.c_uint32
_kernel32.OpenProcess.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_uint32]
_kernel32.OpenProcess.restype = ctypes.c_void_p
_kernel32.CloseHandle.argtypes = [ctypes.c_void_p]
_kernel32.CloseHandle.restype = ctypes.c_int
_kernel32.QueryFullProcessImageNameW.argtypes = [
    ctypes.c_void_p, ctypes.c_uint32, ctypes.c_wchar_p,
    ctypes.POINTER(ctypes.c_uint32)]
_kernel32.QueryFullProcessImageNameW.restype = ctypes.c_int

PROCESS_SET_INFORMATION = 0x0200
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000


def normalize_priority(level) -> str:
    """把请求的优先级规范化；高优先级（high/above_normal/realtime）钳到 normal。"""
    text = str(level if level is not None else "normal").strip().lower()
    text = text.replace("-", "_").replace(" ", "_")
    if text in _PRIORITY_CLASS:
        return text
    if text in _PRIORITY_CLAMP:
        return _PRIORITY_CLAMP[text]
    raise ValueError("未知的优先级：%r（可用 idle/below_normal/normal）" % (level,))


def current_priority_name() -> str:
    value = int(_kernel32.GetPriorityClass(_kernel32.GetCurrentProcess()) or 0)
    if value in _PRIORITY_VALUE_NAME:
        return _PRIORITY_VALUE_NAME[value]
    return _PRIORITY_EXTRA_VALUE_NAME.get(value, "normal")


def _process_image_name(pid: int) -> str:
    try:
        handle = _kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, int(pid))
        if not handle:
            return ""
        try:
            buf = ctypes.create_unicode_buffer(1024)
            size = ctypes.c_uint32(len(buf))
            if _kernel32.QueryFullProcessImageNameW(handle, 0, buf, ctypes.byref(size)):
                return os.path.basename(buf.value)
            return ""
        finally:
            _kernel32.CloseHandle(handle)
    except Exception:
        return ""


def _apply_priority_to_launcher(priority_class: int) -> None:
    """Microsoft Store 版 Python 的 venv 是「转发器 + 真实解释器」两个进程。

    真实解释器才是干活的那个；顺手把同名的父转发器设成同一档，
    这样外部（任务管理器 / Get-Process）看到的进程优先级也一致。
    普通 python.org 安装只有一个进程（父进程是外壳 exe），这里会直接跳过。
    """
    try:
        ppid = os.getppid()
        if not ppid or ppid <= 0:
            return
        # 真实解释器通常叫 python3.13.exe / python3.exe，转发器叫 python.exe，
        # 所以按「双方都是 python*」判断这层转发关系，而不是要求文件名完全相同。
        our_name = _process_image_name(os.getpid()).lower()
        parent_name = _process_image_name(ppid).lower()
        if not our_name.startswith("python") or not parent_name.startswith("python"):
            return
        handle = _kernel32.OpenProcess(
            PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION, False, ppid)
        if not handle:
            return
        try:
            _kernel32.SetPriorityClass(handle, priority_class)
        finally:
            _kernel32.CloseHandle(handle)
    except Exception:
        pass


def apply_priority(level) -> dict:
    """立即对当前进程调用 SetPriorityClass，返回实际生效的优先级。"""
    name = normalize_priority(level)
    priority_class = _PRIORITY_CLASS[name]
    ok = _kernel32.SetPriorityClass(_kernel32.GetCurrentProcess(), priority_class)
    if not ok:
        raise OSError("SetPriorityClass 失败（错误码 %d）" % ctypes.get_last_error())
    _apply_priority_to_launcher(priority_class)
    return {"level": current_priority_name(), "applied": True}


# ---------------------------------------------------------------- 单次读取

def read_now(debug: bool = False) -> list:
    return protocols.read_all(debug=debug)


def _clamp_percent(value):
    if value is None or isinstance(value, bool):
        return None
    try:
        number = int(value)
    except (TypeError, ValueError):
        return None
    if number < 0 or number > 100:
        return None
    return number


def print_readings(readings: list) -> None:
    labels = {"mouse": "鼠标", "keyboard": "键盘"}
    for r in readings:
        if r.key not in labels:
            continue
        label = labels[r.key]
        if r.percent is not None:
            tail = "  %s · %s" % (r.name, r.source)
            if r.stale:
                tail += "（上次读数）"
            print("%s %d%%%s" % (label, r.percent, tail))
        else:
            print("%s --（%s）" % (label, r.error or "未连接"))


# ---------------------------------------------------------------- 服务

class Service:
    """JSON-lines 服务：stdout 只写协议 JSON，调试信息只走 stderr。"""

    def __init__(self, interval: int = DEFAULT_INTERVAL, debug: bool = False,
                 priority: str = "normal", exe_path: str | None = None):
        self.interval = _clamp_interval(interval)
        self.debug = debug
        self.priority = "normal"
        self.stop_event = threading.Event()
        self.q: queue.Queue = queue.Queue()
        self.devices: list[dict] = []
        self.updated_at = 0.0
        self.last_good: dict[str, dict] = {}
        self._out_lock = threading.Lock()
        self._requested_priority = priority
        win32_autostart.configure(exe_path)
        # 应用身份：开始菜单 AUMID 快捷方式（通知/任务栏显示「Wireless Battery」）。幂等，失败不致命。
        try:
            self.identity = win32_autostart.ensure_app_shortcut()
        except Exception:
            self.identity = {"ok": False, "error": "ensure_app_shortcut failed"}

    # -- 输出 ------------------------------------------------------
    def emit(self, obj) -> None:
        line = _json_line(obj)
        with self._out_lock:
            try:
                sys.stdout.write(line + "\n")
                sys.stdout.flush()
            except Exception:
                pass

    def dbg(self, msg: str) -> None:
        """调试信息只走 stderr，且只在 --debug 时输出。"""
        if self.debug:
            try:
                sys.stderr.write("[debug] " + msg + "\n")
                sys.stderr.flush()
            except Exception:
                pass

    # -- 状态 ------------------------------------------------------
    def autostart_state(self) -> dict:
        try:
            return win32_autostart.state()
        except Exception as e:
            self.dbg("autostart state error: " + traceback.format_exc())
            return {
                "appName": APP_NAME,
                "lnkPath": "",
                "startupDir": "",
                "exists": False,
                "approvedEnabled": True,
                "approvedRaw": "",
                "enabled": False,
                "target": "",
                "arguments": "",
                "workingDir": "",
                "expectedTarget": "",
                "expectedArguments": "",
                "matches": False,
                "exeExists": False,
                "error": "读取自启状态失败：%s" % (e,),
            }

    def build_state(self) -> dict:
        return {
            "devices": self.devices,
            "interval": self.interval,
            "updatedAt": int(self.updated_at * 1000),
            "version": VERSION,
        }

    @staticmethod
    def _fallback_readings(error: str) -> list:
        return [
            protocols.Reading(key=protocols.MOUSE_KEY, kind="mouse",
                              name=protocols.LogitechHidpp.NAME, error=error),
            protocols.Reading(key=protocols.KEYBOARD_KEY, kind="keyboard",
                              name=protocols.Vk75.NAME, error=error),
        ]

    def refresh(self) -> dict:
        """读一次全部设备。任何异常都不允许冒泡到服务主循环。"""
        try:
            readings = read_now(debug=self.debug)
        except Exception as e:
            self.dbg("read_all error: " + traceback.format_exc())
            readings = self._fallback_readings("读取失败：%r" % (e,))

        now = time.time()
        devices: list[dict] = []
        seen: set[str] = set()
        for r in readings:
            if r.key in seen:
                continue
            seen.add(r.key)
            prev = self.last_good.get(r.key)
            if r.percent is None and prev and prev.get("percent") is not None:
                # 现有逻辑：读不到时保留上次读数，标记 stale，并写明原因。
                r.percent = prev["percent"]
                if r.charging is None:
                    r.charging = prev.get("charging")
                r.stale = True
                if prev.get("updatedAt"):
                    r.updated_at = float(prev["updatedAt"]) / 1000.0
                if not r.error:
                    r.error = "暂无实时数据"
                if not r.raw:
                    r.raw = prev.get("raw", "")
            d = r.to_dict()
            d["percent"] = _clamp_percent(d.get("percent"))
            if d["charging"] not in (True, False):
                d["charging"] = None
            if d["percent"] is not None:
                self.last_good[r.key] = dict(d)
            devices.append(d)

        if not devices:
            devices = [r.to_dict() for r in self._fallback_readings("未读取到任何设备")]
        self.devices = devices
        self.updated_at = now
        self.dbg("refreshed: " + ", ".join(
            "%s=%s" % (d.get("key"), d.get("percent")) for d in devices))
        return self.build_state()

    # -- 调试命令 --------------------------------------------------
    @staticmethod
    def _device_by_index(index: int) -> hc.HidDevice:
        devs = hc.enumerate_hid()
        if index < 0 or index >= len(devs):
            raise ValueError("设备序号越界：%d（共 %d 个）" % (index, len(devs)))
        return devs[index]

    def cmd_probe(self) -> list:
        return protocols.probe_devices()

    def cmd_feature_dump(self, index: int, max_id: int = 0x40) -> dict:
        dev = self._device_by_index(index)
        with hc.HidConnection(dev.path, debug=self.debug) as conn:
            if conn.feature_len <= 0:
                return {"supported": False, "device": dev.summary(), "reports": []}
            reports = []
            for rid in range(0, max_id + 1):
                data = conn.get_feature(rid)
                if data:
                    reports.append({"id": rid, "length": len(data), "hex": _hex(data)})
            return {"supported": True, "device": dev.summary(),
                    "featureLen": conn.feature_len, "reports": reports}

    def cmd_scan_reports(self, index: int, max_id: int = 0xFF) -> dict:
        dev = self._device_by_index(index)
        with hc.HidConnection(dev.path, debug=self.debug) as conn:
            if conn.feature_len <= 0:
                return {"supported": False, "device": dev.summary(), "ids": []}
            ids = []
            for rid in range(0, max_id + 1):
                if conn.get_feature(rid):
                    ids.append(rid)
            return {"supported": True, "device": dev.summary(), "ids": ids}

    def cmd_send(self, index: int, hex_string: str, mode: str = "output",
                 timeout_ms: int = 800) -> dict:
        dev = self._device_by_index(index)
        cleaned = hex_string.replace(",", " ").replace("0x", " ").split()
        data = bytes(int(x, 16) for x in cleaned if x)
        with hc.HidConnection(dev.path, debug=self.debug) as conn:
            if mode == "feature-read":
                report_id = data[0] if data else 0
                resp = conn.get_feature(report_id)
                return {"ok": resp is not None, "mode": mode,
                        "request": _hex(data), "response": _hex(resp or b"")}
            if mode == "feature-write":
                ok = conn.set_feature(data)
                return {"ok": ok, "mode": mode, "request": _hex(data)}
            out_len = conn.output_len or len(data)
            payload = data + bytes(max(0, out_len - len(data)))
            if not payload:
                raise ValueError("没有可发送的数据")
            written = conn.write_output(payload, out_len)
            responses = []
            deadline = time.time() + max(50, timeout_ms) / 1000.0
            while time.time() < deadline and len(responses) < 6:
                r = conn.read_input(max(20, int((deadline - time.time()) * 1000)))
                if r:
                    responses.append(_hex(r))
            return {"ok": written, "mode": mode, "request": _hex(payload),
                    "responses": responses}

    def cmd_save_profile(self, profile: dict) -> list:
        if not isinstance(profile, dict) or not profile.get("name"):
            raise ValueError("标定配置缺少 name")
        match = profile.get("match") or {}
        if match.get("vendor_id") is None:
            raise ValueError("标定配置缺少 match.vendor_id")
        profiles = [p for p in protocols.load_profiles()
                    if p.get("name") != profile["name"]]
        profiles.append(profile)
        protocols.save_profiles(profiles)
        return protocols.load_profiles()

    def cmd_delete_profile(self, name: str) -> list:
        profiles = [p for p in protocols.load_profiles() if p.get("name") != name]
        protocols.save_profiles(profiles)
        return profiles

    def cmd_test_profile(self, profile: dict) -> dict:
        for d in hc.enumerate_hid():
            if protocols.match_profile(profile, d):
                return protocols.read_custom_profile(profile, d, debug=self.debug).to_dict()
        raise ValueError("没有匹配到 HID 设备")

    # -- 命令分发（在轮询线程里执行，可排队） ------------------------
    def handle_set_interval(self, cmd: dict) -> dict:
        raw = cmd.get("seconds", DEFAULT_INTERVAL)
        try:
            seconds = int(raw)
        except (TypeError, ValueError):
            raise ValueError("seconds 必须是整数：%r" % (raw,))
        self.interval = _clamp_interval(seconds)
        self.dbg("interval -> %d" % self.interval)
        return {"interval": self.interval}

    def handle_set_priority(self, cmd: dict) -> dict:
        data = apply_priority(cmd.get("level", "normal"))
        self.priority = data["level"]
        self.dbg("priority -> %s" % self.priority)
        return data

    def handle(self, cmd: dict):
        name = cmd.get("cmd")
        if name == "state":
            return self.build_state()
        if name == "refresh":
            return self.refresh()
        if name == "set_interval":
            return self.handle_set_interval(cmd)
        if name == "set_priority":
            return self.handle_set_priority(cmd)
        if name == "autostart":
            return self.autostart_state()
        if name == "set_autostart":
            if "enabled" not in cmd:
                raise ValueError("缺少 enabled 字段")
            return win32_autostart.set_enabled(bool(cmd.get("enabled")))
        if name == "probe":
            return self.cmd_probe()
        if name == "feature_dump":
            return self.cmd_feature_dump(int(cmd.get("index", 0)),
                                         int(cmd.get("maxId", 0x40)))
        if name == "scan_reports":
            return self.cmd_scan_reports(int(cmd.get("index", 0)),
                                         int(cmd.get("maxId", 0xFF)))
        if name == "send":
            return self.cmd_send(int(cmd.get("index", 0)),
                                 str(cmd.get("hex", "")),
                                 str(cmd.get("mode", "output")),
                                 int(cmd.get("timeoutMs", 800)))
        if name == "desktop_links":
            return win32_links.ensure_desktop_links(
                os.path.dirname(os.path.abspath(__file__)))
        if name == "profiles":
            return {"path": protocols.profiles_path(),
                    "profiles": protocols.load_profiles()}
        if name == "save_profile":
            return self.cmd_save_profile(cmd.get("profile") or {})
        if name == "delete_profile":
            return self.cmd_delete_profile(str(cmd.get("name", "")))
        if name == "test_profile":
            return self.cmd_test_profile(cmd.get("profile") or {})
        raise ValueError("未知命令：%s" % name)

    # -- 后台轮询线程 ----------------------------------------------
    def _emit_polled_state(self) -> None:
        try:
            state = self.refresh()
        except Exception:
            self.dbg("poll error: " + traceback.format_exc())
            return
        if self.stop_event.is_set():
            return
        self.emit({"type": "state", "data": state})

    def _worker(self) -> None:
        # 不用忙等：queue.get(timeout=下一次轮询剩余时间)，空闲时 CPU 接近 0。
        next_poll = time.monotonic() + self.interval
        while not self.stop_event.is_set():
            try:
                timeout = max(0.05, next_poll - time.monotonic())
                try:
                    cmd = self.q.get(timeout=timeout)
                except queue.Empty:
                    self._emit_polled_state()
                    next_poll = time.monotonic() + self.interval
                    continue
                if cmd is None:
                    break
                cmd_id = cmd.get("id")
                name = cmd.get("cmd")
                try:
                    data = self.handle(cmd)
                    self.emit({"type": "response", "id": cmd_id, "ok": True,
                               "data": data})
                    if name in ("refresh", "set_interval"):
                        # 立刻读一次 / 改间隔后重置轮询计时
                        next_poll = time.monotonic() + self.interval
                except Exception as e:
                    self.dbg("cmd error: " + traceback.format_exc())
                    self.emit({"type": "response", "id": cmd_id, "ok": False,
                               "error": "%s" % (e,)})
            except Exception:
                # 兜底：轮询线程绝不因为单次异常退出
                self.dbg("worker error: " + traceback.format_exc())
                time.sleep(0.2)
                next_poll = time.monotonic() + self.interval

    # -- 主循环 ----------------------------------------------------
    def _apply_startup_priority(self) -> None:
        try:
            data = apply_priority(self._requested_priority)
            self.priority = data["level"]
            self.dbg("startup priority: %r -> %s" % (self._requested_priority,
                                                     self.priority))
        except Exception:
            self.dbg("startup priority error: " + traceback.format_exc())
            self.priority = current_priority_name()

    def run(self) -> int:
        self._apply_startup_priority()
        # 先同步读一次，保证面板一打开就有数据
        try:
            initial_state = self.refresh()
        except Exception:
            self.dbg("initial refresh error: " + traceback.format_exc())
            initial_state = self.build_state()
        self.emit({"type": "ready", "version": VERSION, "data": initial_state})

        worker = threading.Thread(target=self._worker, name="battery-poll",
                                  daemon=True)
        worker.start()
        try:
            for raw in sys.stdin:
                line = raw.strip()
                if not line:
                    continue
                try:
                    cmd = json.loads(line)
                except Exception:
                    self.emit({"type": "response", "id": None, "ok": False,
                               "error": "坏 JSON"})
                    continue
                if not isinstance(cmd, dict):
                    self.emit({"type": "response", "id": None, "ok": False,
                               "error": "命令必须是 JSON 对象"})
                    continue
                name = cmd.get("cmd")
                if name == "shutdown":
                    self.emit({"type": "response", "id": cmd.get("id"),
                               "ok": True, "data": {"bye": True}})
                    break
                if name == "set_priority":
                    # 必须在读 stdin 的线程里立即执行，不排队等轮询。
                    try:
                        data = self.handle_set_priority(cmd)
                        self.emit({"type": "response", "id": cmd.get("id"),
                                   "ok": True, "data": data})
                    except Exception as e:
                        self.emit({"type": "response", "id": cmd.get("id"),
                                   "ok": False, "error": "%s" % (e,)})
                    continue
                cmd["cmd"] = "autostart" if name == "get_autostart" else name
                self.q.put(cmd)
        except KeyboardInterrupt:
            pass
        finally:
            self.stop_event.set()
            self.q.put(None)
            worker.join(timeout=5.0)
        return 0


# ---------------------------------------------------------------- CLI

def _cmd_list() -> None:
    devices = hc.enumerate_hid()
    print("%3s  %-10s %-32s %-12s %-16s %s" % (
        "idx", "VID:PID", "Product", "Usage", "In/Out/Feat", "Instance"))
    for i, d in enumerate(devices):
        print("%3d  %-10s %-32s %-12s %-16s %s" % (
            i, d.vid_pid, (d.product or d.friendly_name or "-")[:32],
            "%04X:%04X" % (d.usage_page, d.usage),
            "%d/%d/%d" % (d.input_len, d.output_len, d.feature_len),
            d.instance_id))


def _cmd_dump_feature(index: int, max_id: int) -> None:
    devs = hc.enumerate_hid()
    if not 0 <= index < len(devs):
        raise SystemExit("设备序号越界")
    dev = devs[index]
    print("# %d  %s  %s" % (index, dev.vid_pid, dev.product or dev.friendly_name))
    with hc.HidConnection(dev.path) as conn:
        if conn.feature_len <= 0:
            print("该接口没有 Feature Report")
            return
        found = 0
        for rid in range(max_id + 1):
            data = conn.get_feature(rid)
            if data:
                found += 1
                print("Feature 0x%02X (%d): %s" % (rid, len(data), _hex(data)))
        print("# 共 %d 条" % found)


def _cmd_send(index: int, hex_string: str, mode: str, timeout_ms: int) -> None:
    svc = Service(debug=True)
    print(json.dumps(svc.cmd_send(index, hex_string, mode, timeout_ms),
                     ensure_ascii=False, indent=2))


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description="Wireless Battery · 无线外设电量（Rust 外壳 + Python HID 服务）")
    parser.add_argument("--once", action="store_true", help="只读一次电量并打印")
    parser.add_argument("--json", action="store_true", help="与 --once 搭配，输出 JSON")
    parser.add_argument("--debug", action="store_true", help="调试输出（stderr）")
    parser.add_argument("--service", action="store_true", help="JSON-lines 服务模式")
    parser.add_argument("--interval", type=int, default=DEFAULT_INTERVAL,
                        help="服务刷新间隔（秒），默认 %d" % DEFAULT_INTERVAL)
    parser.add_argument("--priority", default="normal",
                        help="服务进程优先级：idle|below_normal|normal（更高一律钳到 normal）")
    parser.add_argument("--exe-path", default=None,
                        help="主程序 exe 绝对路径（开机自启快捷方式指向它）")
    parser.add_argument("--list", action="store_true", help="列出所有 HID 接口")
    parser.add_argument("--probe", action="store_true", help="以 JSON 输出 HID 接口详情")
    parser.add_argument("--dump-feature", type=int, metavar="INDEX",
                        help="转储指定 HID 接口的 Feature Report")
    parser.add_argument("--max-id", type=int, default=0x40, help="Feature 扫描的最大 Report ID")
    parser.add_argument("--scan-reports", type=int, metavar="INDEX",
                        help="探测指定接口有效的 Feature Report ID")
    parser.add_argument("--send", nargs=2, metavar=("INDEX", "HEX"),
                        help="向指定接口发送输出报文并读取应答")
    parser.add_argument("--mode", default="output",
                        choices=["output", "feature-read", "feature-write"])
    parser.add_argument("--timeout", type=int, default=800, help="读应答超时（毫秒）")
    parser.add_argument("--autostart", choices=["status", "on", "off"],
                        help="查看/启用/禁用开机自启（启动文件夹 .lnk）")
    parser.add_argument("--install-shortcuts", action="store_true",
                        help="创建桌面「Wireless Battery.lnk」快捷方式（已有同名则跳过）")
    parser.add_argument("--desktop-links", action="store_true",
                        help="--install-shortcuts 的旧别名")
    parser.add_argument("--profiles", action="store_true", help="查看手动标定配置")
    parser.add_argument("--version", action="store_true", help="显示版本")
    args = parser.parse_args(argv)

    if args.service:
        try:
            sys.stdout.reconfigure(encoding="utf-8", errors="replace",
                                   newline="\n", line_buffering=True)
            sys.stderr.reconfigure(encoding="utf-8", errors="replace")
            sys.stdin.reconfigure(encoding="utf-8", errors="replace")
        except Exception:
            pass
        win32_autostart.configure(args.exe_path)
        return Service(interval=args.interval, debug=args.debug,
                       priority=args.priority, exe_path=args.exe_path).run()

    _setup_console()
    win32_autostart.configure(args.exe_path)

    if args.version:
        print("%s %s" % (APP_NAME, VERSION))
        return 0
    if args.list:
        _cmd_list()
        return 0
    if args.probe:
        print(json.dumps(protocols.probe_devices(), ensure_ascii=False, indent=2))
        return 0
    if args.dump_feature is not None:
        _cmd_dump_feature(args.dump_feature, args.max_id)
        return 0
    if args.scan_reports is not None:
        svc = Service(debug=args.debug)
        result = svc.cmd_scan_reports(args.scan_reports, args.max_id)
        print(json.dumps(result, ensure_ascii=False, indent=2))
        return 0
    if args.send:
        _cmd_send(int(args.send[0]), args.send[1], args.mode, args.timeout)
        return 0
    if args.autostart:
        if args.autostart == "status":
            print(json.dumps(win32_autostart.state(), ensure_ascii=False, indent=2))
        elif args.autostart == "on":
            print(json.dumps(win32_autostart.set_enabled(True), ensure_ascii=False,
                             indent=2))
        else:
            print(json.dumps(win32_autostart.set_enabled(False), ensure_ascii=False,
                             indent=2))
        return 0
    if args.install_shortcuts:
        result = win32_links.install_shortcuts(
            os.path.dirname(os.path.abspath(__file__)), args.exe_path)
        print(json.dumps(result, ensure_ascii=False, indent=2))
        return 0
    if args.desktop_links:
        print(json.dumps(win32_links.ensure_desktop_links(
            os.path.dirname(os.path.abspath(__file__))), ensure_ascii=False,
            indent=2))
        return 0
    if args.profiles:
        print(json.dumps({"path": protocols.profiles_path(),
                          "profiles": protocols.load_profiles()},
                         ensure_ascii=False, indent=2))
        return 0
    if args.once or args.json:
        readings = read_now(debug=args.debug)
        if args.json:
            print(json.dumps([r.to_dict() for r in readings], ensure_ascii=False,
                             indent=2))
        else:
            print_readings(readings)
        return 0

    parser.print_help()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())