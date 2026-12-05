# feat: 重构为 Rust 原生外壳，适配 GPW2 / Valkyrie VK75，支持实时电量、单托盘图标与低电量通知

> **#<PR 号>** · Open
> **bakaryo** wants to merge **1 commit** into `yszyszysz233:main`
> from `bakaryo:main`
>
> 源码行数 / 文件数由 GitHub 自动统计 · Commits 1（上游历史保留，重写作为 1 个 commit 叠加）

## 改动

项目上一版是 Electron 前端 + Python 后端的电量托盘；上游 [yszyszysz233/2.4G-battery-viewer](https://github.com/yszyszysz233/2.4G-battery-viewer) 是纯 Python + tkinter/ctypes 的实现。本次把外壳换成 **Rust 原生 Win32 自绘窗口**，Python 只保留 HID 读取和后台服务，任务栏/托盘/通知全部由原生代码完成，不再依赖 Electron/Node。

- **架构**：Rust 外壳通过管道启动嵌入式 Python 服务（`my_devices.py --service --interval 2`），stdout 走 JSON-lines 协议（`ready` / `state` / `response`，命令含 `refresh` / `set_interval` / `set_priority` / `autostart` / `set_autostart` / `shutdown`），窗口只读共享状态，不阻塞 UI。
- **设备适配**：
  - 罗技 G PRO X SUPERLIGHT 2 SE：`046D:C547` LIGHTSPEED 接收器，HID++ 2.0 `0x1004` 直接读设备上报的真实百分比与充电状态，不用电压估算。
  - Valkyrie VK75：`05AC:024F` 2.4G 接收器，厂商接口 `FF60:0061`，私有协议（33 字节、report id `0x00`、带校验和），校验失败的行丢弃并标记。
  - 统一设备服务做 HID 枚举/接口匹配/休眠回退：读不到实时值时保留上一次读数并标「休眠 · 上次读数」，恢复后自动回实时值（鼠标键盘自动休眠属正常现象，不做唤醒/报错处理）。
  - 未适配设备只展示枚举结果与状态，不发送猜测的厂商命令；自定义标定 profile 的读取方式保留。
- **实时电量与通知**：固定 **每 2 秒**自动刷新，没有「后台刷新间隔」设置，也没有手动刷新间隔；单托盘图标显示所有设备中**最低电量**（≥60% 深靛 / 30–59% 琥珀 / <30% 红 / 未知灰），tooltip 汇总每台设备；任一设备跌破 **20% / 10%** 时发 Windows 通知，标题「<设备全名> 电量不足」，正文写设备全名、鼠标/键盘、剩余电量与阈值；同一阈值同一放电周期只提醒一次，充电时清除已提醒标记。通知走 AUMID `WirelessBattery.Desktop`，应用名显示「Wireless Battery」而不是 exe 文件名，也不会是「未知应用」。
- **界面**：换成 Material 风格的浅色小面板（淡紫灰画布、近白卡片、单一深靛主色、大圆角、无阴影），整窗 446×627；大标题 + 靛蓝状态卡（LIVE / 实时监测中 / N 台设备·2 秒刷新·时间）+ 两张白色大数字卡（54% / 71%）+ 白色设备列表卡 + 设置卡（进程优先级 / 低电量提醒 / 开机自启）+ 底部悬浮胶囊导航（立即刷新 / 提醒开关 / 自启开关 / 隐藏）。
- **系统集成**：进程优先级可选「低 / 低于正常 / 中（正常）」，**最高只到「中」**，任何更高请求被钳制，Rust 外壳与 Python 后端同步应用；开机自启写启动文件夹快捷方式（任务管理器可见）；关闭窗口隐藏到托盘，单实例（重复启动只唤起已有窗口）。
- **工程与打包**：`pack.ps1` 做 `cargo build --release` → 组装 `dist/WirelessBattery`（exe + Python 源码 + assets + 嵌入式 Python 运行时）→ 用 `tools/embed_resources.py` 通过 `UpdateResourceW` 写入 ico / manifest / UTF-16 版本信息，替代 windres，避免中文乱码和 MinGW 依赖；`install.ps1` 安装到项目内 `app/`（D 盘，不写 C 盘）并创建桌面/开始菜单/启动项快捷方式与 AUMID 注册；`uninstall.ps1` 负责清理。安装目录约 21 MB（其中 Python 运行时约 20 MB），Rust exe 约 490 KB。
- **仓库整理**：项目按纯英文目录归类到 `D:\Workbench\01-desktop-apps\wireless-battery`，源码、`dist/` 构建产物、`app/` 安装副本分开；旧 Electron 目录、`node_modules`、旧 Python 入口全部移除。Python 侧继续只用标准库 + ctypes，无第三方依赖；Rust 侧为 `windows-sys` / `serde` / `serde_json`。

## 验证

- `pack.ps1`：构建成功，资源嵌入 7 个图标 + 版本信息 2.1.0；任务管理器显示「Wireless Battery · 无线外设电量」，无乱码。
- Windows 真机读取：GPW2 54%、VK75 71%，每 2 秒刷新；休眠时保留上次读数并正确标注；托盘 tooltip 同时列出两台设备。
- 低电量通知端到端（假后端按真实服务协议回 19% → 9%，不是测试气球）：
  - 20% 通知：标题 `Logitech G PRO X SUPERLIGHT 2 SE 电量不足`，正文含设备全名、19%、低于 20%；
  - 10% 通知：`Logitech G PRO X SUPERLIGHT 2 SE 电量不足`，正文含 9%、低于 10%；
  - 两张通知的应用名均为 Wireless Battery（AUMID 生效），同阈值不重复提醒。
- 托盘/任务栏：Win11 溢出区只有 1 个 Wireless Battery 图标（54 徽章）；任务栏按钮 AppID `WirelessBattery.Desktop`；UIA 托盘 tooltip 唯一；单实例启动第二次立即退出。
- 资源与优先级：Rust 进程私有内存约 3 MB，整机空闲 CPU 约 0.1%（16 核合计约 0.05%）；`settings.json` 设 `below_normal` 后 app 与 python 的 `PriorityClass` 均为 BelowNormal，改回 normal 后均为 Normal。
- 窗口：`GetWindowRect` 446×627，DPI 96，默认右下角距边缘 18px。
- Python：`my_devices.py`、`protocols.py`、`hid_core.py`、`win32_*.py` 通过 `python -m compileall`。

## 验证范围与已知限制

- 本次只有两款设备做了真机验证：GPW2 与 VK75，且都通过 **2.4G 接收器**；有线与蓝牙电量未纳入适配范围。
- 未做真实充电/充满状态转换、长时间休眠（>数小时）的回归；充电状态列已实现，但只在模拟数据下验证。
- 目前只验证 Windows 10/11 x64、DPI 96；Per-Monitor-V2 DPI 和标题栏主题已实现，但高缩放比例（125%/150%）未逐一真机回归。
- Win11 新托盘图标默认在 `^` 溢出区，需手动拖出常驻；勿扰/专注助手会压制通知横幅。
- 应用身份（任务管理器/通知显示名）依赖安装脚本注册 AUMID + 开始菜单快捷方式；只拷 exe 单文件运行时显示名可能回退为文件名。
- 未适配设备仅展示状态、不发命令；同型号多接收器的冲突提示与多设备（>2 台）布局未做完整回归。
- 当前实现只包含 GPW2 + VK75 的读取逻辑；ATK/VXE、DARKRIM 等上游设备的读取方式**未合入**本 PR，需要时按统一设备服务继续接入。
- 项目目录曾带 Low 完整性标签（历史迁移遗留），会导致托盘注册失败；现已整体迁到 `D:\Workbench`（普通权限），从源码目录直接运行也不再受限，但仍建议用 `install.ps1` 的安装副本运行。

## 与现有 PR 的关系

- 与 **#2**（Logitech HID++ 特性索引及电压字节序修正）存在重叠：本 PR 同样涉及 `0x1004` 电量特性，但只使用设备上报的真实百分比，不做电压估算；建议 #2 合并后本 PR 再 rebase 一次。
- 与 **#3**（适配 GPW2 / VGN S99 / 迈从 X9，并支持独立设备托盘）方向不同：#3 在 Python/tkinter 外壳内做设备选择与多托盘图标；本 PR 把外壳整体换成 Rust 原生 Win32 自绘窗口，托盘为**单图标显示最低电量**，界面为 Material 风格紧凑面板。设备发现/设备列表/托盘勾选的抽象后续可以按 #3 的思路在 Rust 侧复用，不属于本 PR 范围。
- 与上游现有 ATK/VXE、DARKRIM 逻辑无冲突（本 PR 未改动其 Python 读取模块），但本 PR 只保证 GPW2/VK75 的回归结果。

---

### 推送命令（供参考）

```powershell
cd D:\Workbench\01-desktop-apps\wireless-battery

# fork 的 main 已保留上游历史（f0e983e8）；重写作为 1 个 commit 叠加在它之上
git remote add fork https://github.com/bakaryo/2.4G-battery-viewer.git
git push fork main          # fast-forward，不需要 force
git push fork v2.1.0        # 推送已打好的 tag，触发 Release

# 可选：如果确实要给上游提 PR（不强制）
gh pr create --repo yszyszysz233/2.4G-battery-viewer --base main --head bakaryo:main --title "feat: 重构为 Rust 原生外壳，适配 GPW2 / Valkyrie VK75，支持实时电量、单托盘图标与低电量通知" --body-file docs/PULL_REQUEST.md
```