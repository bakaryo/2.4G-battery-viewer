# -*- coding: utf-8 -*-
"""桌面入口：开始菜单/桌面「Wireless Battery」快捷方式 + 桌面源码目录链接。

目录：优先真符号链接（开发者模式/管理员），降级 junction（mklink /J，无需管理员）。
快捷方式：直接指向主程序 exe（Rust 版「WirelessBattery.exe」）。
          桌面已有同名快捷方式时跳过，绝不覆盖。
"""

from __future__ import annotations

import ctypes
import ctypes.wintypes as wt
import os
import subprocess

import win32_autostart
import win32_lnk

CREATE_NO_WINDOW = 0x08000000

SHORTCUT_NAME = win32_autostart.APP_NAME + ".lnk"  # 桌面快捷方式：Wireless Battery.lnk


def _is_dir_link(path: str) -> bool:
    if not os.path.exists(path) and not os.path.islink(path):
        return False
    if os.path.islink(path):
        return True
    if hasattr(os.path, "isjunction") and os.path.isjunction(path):
        return True
    try:
        attrs = ctypes.windll.kernel32.GetFileAttributesW(path)
        return bool(attrs & 0x400)  # FILE_ATTRIBUTE_REPARSE_POINT
    except Exception:
        return False


def _same_target(link_path: str, target: str) -> bool:
    try:
        return os.path.normcase(os.path.realpath(link_path)) == \
            os.path.normcase(os.path.realpath(target))
    except Exception:
        return False


def create_dir_link(link_path: str, target: str) -> dict:
    if os.path.exists(link_path) or os.path.islink(link_path):
        if _is_dir_link(link_path) and _same_target(link_path, target):
            return {"ok": True, "method": "existing", "message": "已存在且指向正确"}
        return {"ok": False, "method": "existing",
                "message": "已存在同名项目（不是链接或指向别处），未覆盖"}
    # 1) 真符号链接
    try:
        os.symlink(target, link_path, target_is_directory=True)
        return {"ok": True, "method": "symlink", "message": "目录符号链接"}
    except OSError as e:
        sym_err = str(e)
    # 2) junction
    try:
        proc = subprocess.run(
            ["cmd", "/c", "mklink", "/J", link_path, target],
            capture_output=True, text=True, encoding="mbcs", errors="replace",
            creationflags=CREATE_NO_WINDOW,
        )
        if proc.returncode == 0 and os.path.isdir(link_path):
            return {"ok": True, "method": "junction",
                    "message": "目录 junction（无符号链接权限）"}
        return {"ok": False, "method": "junction",
                "message": "junction 失败：%s / %s" % (sym_err, (proc.stdout or proc.stderr).strip())}
    except Exception as e:
        return {"ok": False, "method": "junction", "message": "junction 失败：%r" % (e,)}


def create_exe_shortcut(lnk_path: str, exe_path: str) -> dict:
    """在桌面创建指向 exe 的 .lnk；同名文件已存在则跳过（不覆盖）。"""
    if os.path.exists(lnk_path) or os.path.islink(lnk_path):
        return {"ok": True, "method": "existing", "message": "桌面已有同名快捷方式，跳过"}
    win32_lnk.create_shortcut(
        lnk_path,
        target=exe_path,
        arguments="",
        working_dir=os.path.dirname(exe_path),
        description=win32_autostart.APP_NAME,
        icon_path=exe_path,
    )
    return {"ok": True, "method": "shortcut", "message": "已创建快捷方式"}


def install_shortcuts(project_dir: str, exe_path: str | None = None) -> dict:
    """创建桌面「Wireless Battery.lnk」→ exe，并返回 JSON 可序列化结果。"""
    if exe_path:
        win32_autostart.configure(exe_path)
    exe = win32_autostart.resolve_exe()
    desktop = win32_autostart.desktop_dir()
    results: list[dict] = []

    lnk = os.path.join(desktop, SHORTCUT_NAME)
    try:
        if not os.path.isfile(exe):
            res = {"ok": False, "method": "none",
                   "message": "找不到主程序 exe：%s" % exe}
        else:
            res = create_exe_shortcut(lnk, exe)
    except Exception as e:
        res = {"ok": False, "method": "shortcut",
               "message": "创建快捷方式失败：%r" % (e,)}
    res.update({"kind": "shortcut", "path": lnk, "target": exe})
    results.append(res)

    # 开始菜单身份快捷方式（AUMID → Windows 通知显示成「Wireless Battery」而不是 exe 文件名）
    try:
        identity = win32_autostart.ensure_app_shortcut()
    except Exception as e:  # noqa: BLE001
        identity = {"ok": False, "error": "%r" % (e,)}
    return {
        "exe": exe,
        "exeExists": os.path.isfile(exe),
        "desktop": desktop,
        "startMenu": identity,
        "results": results,
    }


def ensure_desktop_links(project_dir: str) -> list[dict]:
    """兼容旧调用：只返回逐项结果列表。"""
    return install_shortcuts(project_dir).get("results", [])


if __name__ == "__main__":
    import json
    print(json.dumps(install_shortcuts(os.path.dirname(os.path.abspath(__file__))),
                     ensure_ascii=False, indent=2))