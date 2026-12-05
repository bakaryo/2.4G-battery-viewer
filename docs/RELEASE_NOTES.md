# Wireless Battery v2.1.0

首个公开版本：**Rust 原生外壳 + Python HID 后端**，Windows 10/11 无线外设电量小工具。

## 下载

| 文件 | 说明 |
|---|---|
| `WirelessBattery-2.1.0-win64-setup.exe` | **推荐**：免管理员 per-user 安装包，默认装到 `D:\Programs\WirelessBattery`，可选开机自启，可在「设置 → 应用」卸载 |
| `WirelessBattery-2.1.0-win64.zip` | 便携版，解压即用，双击 `WirelessBattery.exe` |
| `SHA256SUMS` | SHA256 校验值（`certutil -hashfile <文件> SHA256` 对照） |

## 这个版本有什么

- 任务栏小窗口 + **单个托盘图标**（数字 = 所有设备中最低电量），每 **2 秒**实时刷新
- 电量跌破 **20% / 10%** 时发 Windows 通知，写明设备全名（Logitech G PRO X SUPERLIGHT 2 SE / Valkyrie VK75）
- 界面为 **Material 风格**浅色紧凑面板（446×627）
- 进程优先级最高「中」、开机自启、单实例、低占用（Rust 进程约 2–3 MB，空闲 CPU 约 0.1%）
- 托盘右键菜单和面板电源图标都能退出；不会留僵尸进程

## 已验证

- 真机读取：GPW2 54%、VK75 71%；休眠保留上次读数
- 通知端到端：19% / 9% 各弹一次，标题含设备全名，应用名显示 Wireless Battery
- 安装/卸载：静默安装 48 文件、快捷方式/AUMID/卸载项正确；卸载后目录/快捷方式/注册表全部清理

## 说明

本项目基于上游 [yszyszysz233/2.4G-battery-viewer](https://github.com/yszyszysz233/2.4G-battery-viewer) 重写；上游没有 LICENSE（默认版权保留），再分发前请阅读仓库里的 [NOTICE](https://github.com/bakaryo/2.4G-battery-viewer/blob/main/NOTICE) 并联系原作者确认许可。
