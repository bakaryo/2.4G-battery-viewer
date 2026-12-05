# Wireless Battery · 无线外设电量

Windows 上读取 2.4G 无线外设电量的小工具。**Rust 原生外壳 + Python HID 后端**，装上即用，不依赖 Electron / 浏览器；**不联网、不写日志、不上传任何数据**。

界面是 Material 风格的浅色紧凑面板（446×627）：任务栏小窗口 + **单个**托盘图标（显示所有设备中最低的电量）+ 每 2 秒实时刷新，电量跌破 **20% / 10%** 时弹 Windows 通知并写明设备全名。

![主面板](docs/panel.png)

本项目是 **[yszyszysz233/2.4G-battery-viewer](https://github.com/yszyszysz233/2.4G-battery-viewer)** 的 Rust 重写 / 衍生版本（上游是纯 Python + ctypes 版本）。改成 Rust 原生外壳的原因：托盘、任务栏、通知、单实例这些系统集成更稳，分发时只有一个安装包，用户不用自己装 Python。

## ⚠️ 只支持这两台设备

这**不是一个通用工具**。协议是逆向我们这两台具体设备得到的——换成别的鼠标或键盘，大概率一个字节都读不出来（界面会显示「未连接 / 读数异常」）。

| 设备 | VID:PID | 读取方式 |
|---|---|---|
| 罗技 G PRO X SUPERLIGHT 2 SE | `046D:C547` | LIGHTSPEED 接收器，Logitech HID++ 2.0 特性 `0x1004`，直接读设备上报的真实百分比与充电状态 |
| Valkyrie VK75 | `05AC:024F` | 2.4G 接收器，厂商接口 `FF60:0061`，私有协议（33 字节、report id `0x00`、CRC 校验；校验失败即丢弃该帧） |

**你的设备不在这两行里？** 别硬改这个仓库——看下面「用 prompt 做一份你自己的」。

## 功能

| 功能 | 说明 |
|---|---|
| 任务栏窗口 | 启动即出现独立小窗口，任务栏有单独的按钮和图标 |
| 单托盘图标 | 图标上的数字 = 所有设备里**最低**的电量（≥60% 深靛 / 30–59% 琥珀 / <30% 红 / 未知灰）；悬停 tooltip 列出每台设备电量与更新时间 |
| 每 2 秒实时刷新 | 面板与托盘同步；没有「刷新间隔」设置，也没有手动刷新按钮的依赖，底部「立即刷新」只做一次立即拉取 |
| 20% / 10% 通知 | 标题「<设备全名> 电量不足」，正文写设备全名、鼠标/键盘、剩余电量与阈值；同一阈值同一放电周期只提醒一次，充电时清除 |
| 进程优先级 | 低 / 低于正常 / 中（正常），**最高只到「中」**；同时作用于 Rust 外壳和 Python 后端 |
| 开机自启 | 快捷方式放「启动」文件夹，任务管理器 →「启动」里能直接看到、启用/禁用 |
| 单实例 | 重复启动只把已有窗口叫到前台，不会开第二个进程 |
| 低占用 | Rust 进程任务管理器内存约 2–3 MB，空闲 CPU 约 0.1% |
| 应用身份 | 通知和任务栏显示「Wireless Battery」，不是 exe 文件名（AUMID `WirelessBattery.Desktop`） |

## 安装

### 从 Releases 安装（普通用户，推荐）

去 [Releases](https://github.com/bakaryo/2.4G-battery-viewer/releases) 下载：

- **`WirelessBattery-2.1.0-win64-setup.exe`（推荐）**：NSIS per-user 安装包，**不需要管理员权限**；默认装到 `D:\Programs\WirelessBattery`（有 D 盘时，否则 `%LOCALAPPDATA%\Programs\WirelessBattery`），安装时可改目录；可选开机自启；安装后在「设置 → 应用 → 已安装的应用」里可卸载。
- `WirelessBattery-2.1.0-win64.zip`：便携版，解压即用，双击 `WirelessBattery.exe` 即可运行。
- `SHA256SUMS`：校验文件，用 `certutil -hashfile <文件> SHA256` 对照。

### 从源码运行 / 构建

需要 Rust 工具链（rustup + `x86_64-pc-windows-gnu` 目标，**不需要 MSVC / MinGW**）。

```powershell
powershell -ExecutionPolicy Bypass -File pack.ps1      # 编译并组装 dist\WirelessBattery
powershell -ExecutionPolicy Bypass -File install.ps1   # 安装到项目内 app\ 并建快捷方式
```

只调试 Python 读取逻辑（不需要 Rust）：

```powershell
python my_devices.py --once      # 读一次，打印后退出
python my_devices.py --service   # JSON-lines 服务模式（Rust 外壳用这个）
```

## 使用

- **主窗口**：两张白色大数字卡显示鼠标 / 键盘百分比（带状态圆点）+ 设备列表卡 + 设置卡（优先级 / 低电量提醒 / 开机自启）+ 底部胶囊导航（立即刷新 / 提醒开关 / 自启开关 / 隐藏）。
- **托盘图标**：左键切换主窗口显示/隐藏；右键菜单：显示主窗口 / 立即刷新 / 低电量提醒 / 开机自启 / 退出。
- **关闭窗口**：只是隐藏到托盘，后台继续监控；点托盘菜单「退出」才真正结束。
- **通知**：需要系统允许 Wireless Battery 通知；勿扰模式 / 专注助手会压住通知横幅。

## 用 prompt 做一份你自己的

这套东西的价值不只在代码，更在**方法**。上游作者把逆向设备电量协议的全过程和结论写成了一份 prompt：
把它交给一个**能动手的 Agent**（WorkBuddy / CodeBuddy / Cursor / Claude Code 这类能执行命令、读写文件的），按你自己的设备重做一份。

- 上游 prompt：**[PROMPT.md](https://github.com/yszyszysz233/2.4G-battery-viewer/blob/main/PROMPT.md)**
- 为什么必须是 Agent 而不是聊天 AI：要枚举本机 HID 接口、抓真实报文、试发命令、爆破 CRC、再真机验证——每一步都得实际在这台电脑上跑起来。
- 本仓库的读取逻辑也是从同一套方法开始，之后把外壳换成了 Rust（协议部分保留在 `protocols.py` / `hid_core.py`）。

换成你的设备时，只需要把 prompt 里「要读的两台设备」替换掉；VID/PID 在设备管理器 → 属性 → 详细信息 → 硬件 Id 里查（形如 `HID\VID_XXXX&PID_YYYY`）。

## 环境要求

- Windows 10 / 11 x64
- 安装包用户：**什么都不用装**（自带 Python 3.13 embeddable 运行时，Rust exe 约 490 KB）
- 源码构建：Rust 工具链 + `x86_64-pc-windows-gnu` 目标；Python 3.10+ 仅用于单独调试读取逻辑

## 目录说明

| 文件 | 说明 |
|---|---|
| `tray-app/src/main.rs` | 入口：单实例互斥量、AUMID 应用身份、GDI+ 启动、消息循环 |
| `tray-app/src/window.rs` | 主窗口：Material 风格面板绘制、交互、通知文案 |
| `tray-app/src/tray.rs` | 单个托盘图标（数字徽章）、tooltip、右键菜单、气泡通知 |
| `tray-app/src/backend.rs` | 启动/守护 Python 服务进程、JSON-lines 协议、20%/10% 阈值检测 |
| `tray-app/src/theme.rs` | Material 浅色设计令牌（画布 / 卡片 / 主色 / 语义色 / 等级色） |
| `tray-app/src/settings.rs` / `priority.rs` / `state.rs` / `util.rs` | 设置持久化 / 进程优先级 / 共享状态 / 时间与编码工具 |
| `tray-app/src/gdiplus.rs` / `win32.rs` | GDI+ 平面 API 绑定 / Win32 薄封装 |
| `my_devices.py` | Python 服务入口（`--once` / `--service` / `--install-shortcuts` / `--autostart` 等） |
| `protocols.py` | Logitech HID++ 2.0、VK75 私有协议、自定义标定 profile |
| `hid_core.py` | 纯 ctypes 的 HID 枚举 / 读写（独立读句柄 + 超时，不阻塞主循环） |
| `win32_lnk.py` / `win32_autostart.py` / `win32_links.py` | 纯 ctypes COM 创建 `.lnk`、开机自启、桌面/开始菜单入口 |
| `tools/embed_resources.py` | 给 exe 写图标 / manifest / 版本信息（`UpdateResourceW`，免 windres） |
| `installer/` / `tools/build_installer.ps1` | NSIS 安装包脚本与构建脚本 |
| `pack.ps1` / `install.ps1` / `uninstall.ps1` / `release.ps1` | 打包 / 安装 / 卸载 / 发布（安装包 + 便携 zip + SHA256SUMS） |
| `docs/` | 截图（panel / tray / notification / 20% 与 10% 通知） |

## 两个值得一提的实现细节

1. **通知认的是「应用身份」而不是 exe 文件名**：`SetCurrentProcessExplicitAppUserModelID("WirelessBattery.Desktop")` + 开始菜单里带同一 AUMID 的快捷方式 + `HKCU\Software\Classes\AppUserModelId\WirelessBattery.Desktop` 注册。这样 Windows 通知和任务管理器都显示「Wireless Battery」，而不是「未知应用」或 `WirelessBattery.exe`。托盘气泡通知用 `NIM_MODIFY` + `NIF_INFO`（`NIIF_USER | NIIF_LARGE_ICON`），头像就是托盘那个数字图标。
2. **单个托盘图标 + 每 2 秒刷新数字**：托盘图标不删了重加（`NIM_DELETE` 后 `NIM_MODIFY` 改不回来），只做 `NIM_MODIFY` 换图标；数字徽章按等级变色；DPI 走 Per-Monitor-V2；关闭窗口只隐藏，退出走托盘菜单。

## 隐私

- **不联网**：没有任何 http / socket / urllib / 遥测调用，所有读取都在本地 HID 层完成。
- **不写日志**：默认不产生日志文件；只有设置环境变量 `BATTERY_TRAY_DEBUG=1` 时才写 `%TEMP%\battery-tray-debug.log`。
- **不上传**：设备序列号、地址等信息只在内存里用，不落盘。

## 与上游的差异

| 方面 | 上游 | 本仓库 |
|---|---|---|
| 外壳 | Python + tkinter 面板，ctypes 托盘 | Rust 原生 Win32 + GDI+ 自绘外壳 |
| 界面 | 简洁面板（两张卡片） | Material 风格浅色紧凑面板（446×627） |
| 刷新 | `SetTimer` 驱动，默认 60 秒可调 | 固定每 2 秒实时刷新 |
| 托盘 | 每台设备一个数字图标 | 单个图标，徽章显示全部设备最低电量 |
| 通知 | 无低电量阈值提醒 | 20% / 10% Windows 通知（带设备全名） |
| 设备 | ATK/VXE 无线鼠标、DARKRIM SHADOW 耳机 | Logitech G PRO X SUPERLIGHT 2 SE、Valkyrie VK75 |
| 分发 | 源码运行（需自装 Python 3.10+） | exe 安装包（NSIS per-user，免管理员）/ 便携目录，自带 Python 3.13 |
| 构建 | 无 | `pack.ps1` / `release.ps1` / GitHub Actions |

上游代码与协议实现的版权归原作者所有，详见 [NOTICE](NOTICE)。

## 卸载

- 安装包版本：Windows「设置 → 应用 → 已安装的应用」里卸载 Wireless Battery，或运行安装目录里的 `Uninstall.exe`。
- 源码安装版本：`powershell -ExecutionPolicy Bypass -File uninstall.ps1`（加 `-KeepSettings` 保留设置）。

## 数据位置

- `%APPDATA%\WirelessBattery\settings.json`：窗口位置、进程优先级、低电量提醒开关、已提醒过的阈值（每台设备 20 / 10）。
- `HKCU\Software\Classes\AppUserModelId\WirelessBattery.Desktop`：应用身份（通知 / 任务栏显示名与图标）。
- 桌面 `Wireless Battery.lnk`、开始菜单 `Wireless Battery.lnk`、启动文件夹 `Wireless Battery.lnk`。

## 已知说明 / 注意

- **鼠标、键盘自动休眠是正常现象**：休眠时读不到实时值，程序保留上一次读数并标注「休眠 · 上次读数」（百分比仍显示上次值），恢复使用后自动更新回实时值；不需要特殊处理。
- **Win11 托盘溢出区**：新托盘图标默认收进任务栏右下角的 **^** 溢出区，拖到任务栏上就能常驻显示。
- **勿扰模式 / 专注助手**：会压住通知横幅；验收通知时先关闭，并在「设置 → 系统 → 通知」里确认 Wireless Battery 已允许通知。
- **低完整性目录**：如果从受管/低完整性目录（例如某些安全软件限制的目录）直接运行 exe，托盘注册会失败（`Shell_NotifyIconW` 返回 `ERROR_ACCESS_DENIED`）。用安装包安装到普通目录，或把程序放到非受管目录即可。

## 说明

私有协议部分是通过逆向厂商软件 + 抓包分析得到的，仅供学习与个人使用。上游仓库没有 LICENSE 文件（默认版权保留，并非 MIT/GPL），本仓库暂不添加统一 LICENSE，使用、修改、再分发前请先阅读 [NOTICE](NOTICE) 并联系原作者确认许可。

## 上游与致谢

- 上游项目：[yszyszysz233/2.4G-battery-viewer](https://github.com/yszyszysz233/2.4G-battery-viewer)
- 本仓库（fork）：[bakaryo/2.4G-battery-viewer](https://github.com/bakaryo/2.4G-battery-viewer)

本项目的起点是上游这个纯 Python + ctypes 的「设备电量查看器」；本仓库沿用「纯本机、零第三方 Python 依赖、不联网、不写日志」的思路，把外壳与系统集成用 Rust 重写，并新增了 20%/10% 通知、单托盘最低电量、安装包等。
