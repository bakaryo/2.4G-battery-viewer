# -*- coding: utf-8 -*-
"""开机自启：在「启动」文件夹里创建 .lnk（任务管理器 →「启动」可见、可禁用）。

快捷方式目标是指定的主程序 exe（Rust 版「WirelessBattery.exe」），参数为空，
工作目录为 exe 所在目录，图标也用 exe。不再经过 wscript / start.vbs / Electron。

- 启动时只读真实状态，绝不在启动流程里自动纠正用户设置。
- 只在用户显式 set_autostart / --autostart on 时才创建或删除。
- 读写 StartupApproved 注册表，让界面勾选框与任务管理器一致。
"""

from __future__ import annotations

import ctypes
import ctypes.wintypes as wt
import os
import winreg

import win32_lnk

APP_NAME = "Wireless Battery"
LNK_NAME = APP_NAME + ".lnk"

# 应用身份（AppUserModelID）：必须与 Rust 主程序里 SetCurrentProcessExplicitAppUserModelID
# 的字符串完全一致，Windows 通知/任务栏才会显示成「Wireless Battery」而不是 exe 文件名。
AUMID = "WirelessBattery.Desktop"
# 开始菜单里的身份快捷方式（Windows 靠它把 AUMID 解析成显示名+图标）
START_MENU_LNK_NAME = APP_NAME + ".lnk"
CSIDL_PROGRAMS = 0x0002

shell32 = ctypes.WinDLL("shell32", use_last_error=True)
CSIDL_STARTUP = 0x0007
CSIDL_DESKTOPDIRECTORY = 0x0010

# 没传 --exe-path 时的查找顺序（相对项目目录）
_EXE_CANDIDATES = (
    "WirelessBattery.exe",
    "battery-tray.exe",
    os.path.join("dist", "WirelessBattery", "WirelessBattery.exe"),
)

# --exe-path 传入的绝对路径；空表示按 _EXE_CANDIDATES 自动查找
_configured_exe = ""


def configure(exe_path: str | None) -> None:
    """由服务/CLI 在启动时注入主程序路径（Rust 外壳会传 --exe-path）。"""
    global _configured_exe
    _configured_exe = os.path.abspath(exe_path) if exe_path else ""


def project_dir() -> str:
    return os.path.dirname(os.path.abspath(__file__))


def exe_candidates() -> list[str]:
    if _configured_exe:
        return [_configured_exe]
    return [os.path.join(project_dir(), rel) for rel in _EXE_CANDIDATES]


def resolve_exe() -> str:
    """返回主程序 exe 路径：优先 --exe-path，否则按候选顺序找实际存在的那个。"""
    candidates = exe_candidates()
    for path in candidates:
        if os.path.isfile(path):
            return path
    return candidates[0]


def expected_target() -> str:
    return resolve_exe()


def expected_arguments() -> str:
    return ""


def expected_working_dir() -> str:
    exe = resolve_exe()
    return os.path.dirname(exe)


def shell_folder(csidl: int) -> str:
    buf = ctypes.create_unicode_buffer(260)
    shell32.SHGetFolderPathW.argtypes = [wt.HWND, ctypes.c_int, wt.HANDLE,
                                         wt.DWORD, wt.LPWSTR]
    shell32.SHGetFolderPathW.restype = ctypes.c_long
    hr = shell32.SHGetFolderPathW(None, csidl, None, 0, buf)
    if hr != 0:
        raise OSError("SHGetFolderPathW failed: 0x%08X" % (hr & 0xFFFFFFFF))
    return buf.value


def startup_dir() -> str:
    return shell_folder(CSIDL_STARTUP)


def lnk_path() -> str:
    return os.path.join(startup_dir(), LNK_NAME)


def desktop_dir() -> str:
    return shell_folder(CSIDL_DESKTOPDIRECTORY)


def start_menu_dir() -> str:
    return shell_folder(CSIDL_PROGRAMS)


def app_lnk_path() -> str:
    return os.path.join(start_menu_dir(), START_MENU_LNK_NAME)


def _register_aumid(exe: str) -> bool:
    r"""把 AUMID 注册到 HKCU\Software\Classes\AppUserModelId，通知才会显示「Wireless Battery」。"""
    try:
        key = winreg.CreateKeyEx(
            winreg.HKEY_CURRENT_USER,
            "Software\\Classes\\AppUserModelId\\" + AUMID,
            0, winreg.KEY_SET_VALUE)
        with key:
            winreg.SetValueEx(key, "DisplayName", 0, winreg.REG_SZ, APP_NAME)
            winreg.SetValueEx(key, "IconUri", 0, winreg.REG_SZ, exe)
            winreg.SetValueEx(key, "ShowInSettings", 0, winreg.REG_DWORD, 1)
        return True
    except OSError:
        return False


def ensure_app_shortcut() -> dict:
    """确保开始菜单里有带 AUMID 的「Wireless Battery」快捷方式（通知显示名/图标靠它）。

    幂等：不存在或目标不对才重建；失败不抛异常，只返回结果。
    """
    exe = resolve_exe()
    path = app_lnk_path()
    result = {"ok": False, "path": path, "target": exe, "aumid": AUMID}
    if not os.path.isfile(exe):
        result["error"] = "找不到主程序 exe：%s" % exe
        return result
    result["aumidRegistered"] = _register_aumid(exe)
    try:
        if os.path.isfile(path):
            info = win32_lnk.read_shortcut(path)
            if _same_path(info.get("target", ""), exe):
                result["ok"] = True
                result["message"] = "已存在"
                return result
        win32_lnk.create_shortcut(
            path,
            target=exe,
            arguments="",
            working_dir=os.path.dirname(exe),
            description=APP_NAME + " · 无线外设电量",
            icon_path=exe,
            aumid=AUMID,
        )
        result["ok"] = True
        result["message"] = "已创建/更新"
    except Exception as e:  # noqa: BLE001 - 身份快捷方式失败不致命
        result["error"] = "%r" % (e,)
    return result


def _approved_reg_path() -> str:
    return r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder"


def read_approved(name: str = LNK_NAME) -> tuple[bool, str]:
    """返回 (是否启用, 原始十六进制)。注册表没有该项时默认启用。"""
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, _approved_reg_path()) as key:
            data, _typ = winreg.QueryValueEx(key, name)
        raw = bytes(data)
        if not raw:
            return True, ""
        # 已知：0x02.. = 启用；0x03.. = 禁用。用最低位判断，避免误伤其他状态位。
        return (raw[0] & 1) == 0, raw.hex()
    except FileNotFoundError:
        return True, ""
    except OSError:
        return True, ""


def write_approved(name: str, enabled: bool) -> None:
    """通过界面修改时同步 StartupApproved；启用时删掉记录（默认即启用）。"""
    with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, _approved_reg_path(), 0,
                            winreg.KEY_SET_VALUE) as key:
        if enabled:
            try:
                winreg.DeleteValue(key, name)
            except FileNotFoundError:
                pass
        else:
            winreg.SetValueEx(key, name, 0, winreg.REG_BINARY,
                              bytes([0x03] + [0] * 11))


def _same_path(a: str, b: str) -> bool:
    if not a or not b:
        return False
    try:
        return os.path.normcase(os.path.abspath(a)) == \
            os.path.normcase(os.path.abspath(b))
    except Exception:
        return False


def _matches(target: str, arguments: str) -> bool:
    """matches：目标就是当前主程序 exe，且没有多余参数。"""
    if not target:
        return False
    if not _same_path(target, resolve_exe()):
        return False
    return not (arguments or "").strip()


def state() -> dict:
    path = lnk_path()
    exists = os.path.isfile(path)
    approved_enabled, approved_raw = read_approved()
    info = win32_lnk.read_shortcut(path) if exists else {}
    target = info.get("target", "")
    args = info.get("arguments", "")
    expected = resolve_exe()
    return {
        "appName": APP_NAME,
        "lnkPath": path,
        "startupDir": startup_dir(),
        "exists": exists,
        "approvedEnabled": approved_enabled,
        "approvedRaw": approved_raw,
        "enabled": bool(exists and approved_enabled),
        "target": target,
        "arguments": args,
        "workingDir": info.get("workingDir", ""),
        "expectedTarget": expected,
        "expectedArguments": expected_arguments(),
        "matches": _matches(target, args),
        "exeExists": os.path.isfile(expected),
    }


def set_enabled(enabled: bool) -> dict:
    """只有用户明确操作时才创建/删除，别在启动流程里调用。"""
    path = lnk_path()
    if enabled:
        exe = resolve_exe()
        if not os.path.isfile(exe):
            raise FileNotFoundError(
                "找不到主程序 exe：%s（可用 --exe-path 指定）" % exe)
        win32_lnk.create_shortcut(
            path,
            target=exe,
            arguments="",
            working_dir=os.path.dirname(exe),
            description=APP_NAME,
            icon_path=exe,
        )
        write_approved(LNK_NAME, True)
    else:
        try:
            os.remove(path)
        except FileNotFoundError:
            pass
        write_approved(LNK_NAME, False)
    return state()


if __name__ == "__main__":
    import json
    print(json.dumps(state(), ensure_ascii=False, indent=2))