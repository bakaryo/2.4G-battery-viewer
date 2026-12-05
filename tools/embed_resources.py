# -*- coding: utf-8 -*-
"""把图标 / manifest / 版本信息写进 exe（不需要 MinGW windres）。

用法：
  python tools/embed_resources.py <exe> <ico> <manifest> --version 2.1.0 --product "Wireless Battery"

原理：BeginUpdateResourceW / UpdateResourceW / EndUpdateResourceW（Windows PE 资源编辑）。
版本信息手工序列化为 VS_VERSIONINFO，字符串是 UTF-16，所以中文不会乱码。
"""

from __future__ import annotations

import argparse
import ctypes
import ctypes.wintypes as wt
import os
import struct

RT_ICON = 3
RT_GROUP_ICON = 14
RT_VERSION = 16
RT_MANIFEST = 24

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
kernel32.BeginUpdateResourceW.argtypes = [wt.LPCWSTR, wt.BOOL]
kernel32.BeginUpdateResourceW.restype = wt.HANDLE
kernel32.UpdateResourceW.argtypes = [wt.HANDLE, ctypes.c_void_p, ctypes.c_void_p,
                                     wt.WORD, ctypes.c_void_p, wt.DWORD]
kernel32.UpdateResourceW.restype = wt.BOOL
kernel32.EndUpdateResourceW.argtypes = [wt.HANDLE, wt.BOOL]
kernel32.EndUpdateResourceW.restype = wt.BOOL


def _align4(data: bytes) -> bytes:
    return data + b"\x00" * ((-len(data)) % 4)


def _u16(value: int) -> bytes:
    return struct.pack("<H", value & 0xFFFF)


def _wstr(text: str) -> bytes:
    return text.encode("utf-16-le") + b"\x00\x00"


def _version_block(key: str, value: bytes, value_length: int, block_type: int,
                   children: list[bytes]) -> bytes:
    body = _u16(0) + _u16(value_length) + _u16(block_type) + _wstr(key)
    body = _align4(body) + value
    body = _align4(body)
    for child in children:
        body += child
    body = _align4(body)
    return _u16(len(body)) + body[2:]


def _string_table(strings: dict[str, str]) -> bytes:
    entries = []
    for key, value in strings.items():
        encoded = _wstr(value)
        block = _u16(0) + _u16(len(encoded) // 2) + _u16(1) + _wstr(key)
        block = _align4(block) + encoded
        block = _align4(block)
        entries.append(_u16(len(block)) + block[2:])
    return _version_block("040904B0", b"", 0, 1, entries)


def _fixed_file_info(version: tuple[int, int, int, int]) -> bytes:
    major, minor, build, revision = version
    return struct.pack(
        "<13I",
        0xFEEF04BD,
        0x00010000,
        (major << 16) | minor,
        (build << 16) | revision,
        (major << 16) | minor,
        (build << 16) | revision,
        0x3F,
        0x0,
        0x40004,
        0x1,
        0x0,
        0x0,
        0x0,
    )


def build_version_resource(strings: dict[str, str],
                           version: tuple[int, int, int, int]) -> bytes:
    fixed = _fixed_file_info(version)
    string_file_info = _version_block("StringFileInfo", b"", 0, 1,
                                     [_string_table(strings)])
    var_file_info = _version_block(
        "VarFileInfo", b"", 0, 1,
        [_version_block("Translation", struct.pack("<II", 0x0409, 1200), 4, 0, [])],
    )
    return _version_block("VS_VERSION_INFO", fixed, 52, 0,
                          [string_file_info, var_file_info])


def load_ico(path: str) -> tuple[list[bytes], bytes]:
    with open(path, "rb") as handle:
        data = handle.read()
    if len(data) < 6 or data[0:4] != b"\x00\x00\x01\x00":
        raise ValueError("不是 .ico 文件: %s" % path)
    count = struct.unpack_from("<H", data, 4)[0]
    images: list[bytes] = []
    entries = []
    for index in range(count):
        offset = 6 + index * 16
        width, height, colors, _res, planes, bitcount, size, pos = struct.unpack_from(
            "<BBBBHHII", data, offset)
        images.append(data[pos:pos + size])
        entries.append((width, height, colors, planes, bitcount, size, index + 1))
    group = struct.pack("<HHH", 0, 1, count)
    for width, height, colors, planes, bitcount, size, icon_id in entries:
        group += struct.pack("<BBBBHHIH", width, height, colors, 0, planes, bitcount,
                             size, icon_id)
    return images, group


def update(exe_path: str, resources: list[tuple[int, int, bytes]]) -> None:
    handle = kernel32.BeginUpdateResourceW(exe_path, False)
    if not handle:
        raise OSError("BeginUpdateResourceW 失败: %d" % ctypes.get_last_error())
    try:
        for resource_type, name, blob in resources:
            buffer = ctypes.create_string_buffer(blob, len(blob))
            ok = kernel32.UpdateResourceW(
                handle,
                ctypes.c_void_p(resource_type),
                ctypes.c_void_p(name),
                0x0409,
                buffer,
                len(blob),
            )
            if not ok:
                raise OSError("UpdateResourceW 失败 type=%d name=%d err=%d" % (
                    resource_type, name, ctypes.get_last_error()))
    finally:
        if not kernel32.EndUpdateResourceW(handle, False):
            raise OSError("EndUpdateResourceW 失败: %d" % ctypes.get_last_error())


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description="给 exe 写入图标/manifest/版本信息")
    parser.add_argument("exe")
    parser.add_argument("ico")
    parser.add_argument("manifest")
    parser.add_argument("--version", default="2.1.0")
    parser.add_argument("--product", default="Wireless Battery")
    parser.add_argument("--description", default="Wireless Battery · 无线外设电量")
    parser.add_argument("--company", default="Wireless Battery")
    parser.add_argument("--original-filename", default="WirelessBattery.exe")
    args = parser.parse_args(argv)

    if not os.path.isfile(args.exe):
        raise SystemExit("找不到 exe：%s" % args.exe)

    parts = [int(part) for part in args.version.split(".")]
    while len(parts) < 4:
        parts.append(0)
    version = tuple(parts[:4])

    images, group = load_ico(args.ico)
    strings = {
        "CompanyName": args.company,
        "FileDescription": args.description,
        "FileVersion": args.version,
        "InternalName": "WirelessBattery",
        "LegalCopyright": args.company,
        "OriginalFilename": args.original_filename,
        "ProductName": args.product,
        "ProductVersion": args.version,
    }
    version_blob = build_version_resource(strings, version)

    resources: list[tuple[int, int, bytes]] = []
    for index, blob in enumerate(images):
        resources.append((RT_ICON, index + 1, blob))
    resources.append((RT_GROUP_ICON, 1, group))
    resources.append((RT_VERSION, 1, version_blob))
    with open(args.manifest, "rb") as handle:
        resources.append((RT_MANIFEST, 1, handle.read()))

    update(args.exe, resources)
    print("resources embedded: %d icons, version %s" % (len(images), args.version))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
