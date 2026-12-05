# 设备电量查看器

> **本仓库 vs 上游（速览）**：本仓库是 [yszyszysz233/2.4G-battery-viewer](https://github.com/yszyszysz233/2.4G-battery-viewer) 的 **Rust 原生重写 / fork 版本**。
>
> - **外壳**：Python/tkinter + ctypes 托盘 → **Rust 原生 Win32 + GDI+ 自绘**（安装包自带 Python 运行时，用户不用装 Python）
> - **界面**：Material 风格浅色小面板（446×627），单个托盘图标显示所有设备中最低电量
> - **实时电量**：固定**每 2 秒**自动刷新（上游默认 60 秒可调）
> - **通知**：新增 **20% / 10% Windows 低电量通知**（标题/正文带设备全名，应用名显示 Wireless Battery）
> - **适配设备**：ATK/VXE + DARKRIM → **罗技 G PRO X SUPERLIGHT 2 SE + 瓦尔基里 Valkyrie VK75**
> - **分发**：新增 **exe 安装包（免管理员）/ 便携 zip / GitHub Actions Release**
>
> 详细改动、构建方式与许可证说明见文末 **[「本仓库改动了什么」](#本仓库改动了什么rust-重写版)**。下面先保留上游 README 原文。

Windows 上读取 2.4G 无线外设电量的小工具。**纯 ctypes 调系统 DLL，零第三方依赖**——
不用 hidapi、不用 pystray、不用 Pillow、不用 pywin32，装了 Python 就能跑。

## ⚠️ 只支持这两台设备

这**不是一个通用工具**。协议是逆向我们这两台具体设备得到的——换成别的鼠标或耳机，
大概率一个字节都读不出来（界面会显示「没有可用的读取方式」）。

| 设备 | VID:PID | 读取方式 |
|---|---|---|
| ATK / VXE 无线鼠标 | `373B:1216` | usage page `0xFF05`，Report ID `0x08`，请求 `7D 72 02 00 01 07 01`，电量取回复第 7 字节 |
| DARKRIM SHADOW 耳机（杰理方案 dongle） | `3654:6901` | 私有 TLV 协议：`CRC16-CCITT-FALSE` over `帧[1:10+len]`（大端），TLV `0x01` 即电量 |

**你的设备不在这两行里？** 别硬改这个仓库，往下看「用 prompt 做一份你自己的」。

## 使用方法

```bash
python my_devices.py
```

面板里会显示两台设备的电量，默认自动刷新，底部可以改刷新间隔。

- 只想看一眼：`python my_devices.py --once` —— 打印后退出
- 想摸新设备的协议：`python app.py` —— 完整调试版，可枚举接口、转储 Feature Report、探测 Report ID、手动标定

## 用 prompt 做一份你自己的

这套东西的价值不在代码，在**方法**。下面这段 prompt 把我做这个工具的全过程和结论都写进去了，
交给一个**能动手的 Agent** 就能按你自己的设备重做一份。

> **为什么必须是 Agent，不能是聊天 AI？**
> 这不是「写点代码」的活：要枚举本机 HID 接口、抓真实报文、试发命令、爆破 CRC、
> 再到真机上验证——每一步都得**实际在这台电脑上跑起来**。
> 纯聊天窗口只能给你一段猜出来的代码；能执行命令、能读写文件的 Agent 才调得通。
> （WorkBuddy / CodeBuddy / Cursor / Claude Code 这类都属于 Agent。）

1. **复制**下面折叠块里的 prompt（或直接打开 [`PROMPT.md`](https://github.com/yszyszysz233/2.4G-battery-viewer/blob/main/PROMPT.md)）
2. **贴给一个 Agent**：WorkBuddy / CodeBuddy / Cursor / Claude Code 这类都行（关键是要能执行命令、读写文件）
3. **换成你的设备**：把 prompt 里「要读的两台设备」那一段替换掉。
   不知道 VID/PID 就这样查：设备管理器 → 右键设备 → 属性 → 详细信息 → 硬件 Id，
   会看到形如 `HID\VID_XXXX&PID_YYYY` 的值
4. **让它跑通**：Agent 会给出一套初始实现。如果读不到电量，让它用完整版的
   「原始探测 + 手动标定」把真实协议摸出来，再把结果补回 prompt 的协议段

prompt 里已经写好了硬性约束、协议模板、7 条会踩的坑和验收标准，照做基本不会返工。

<details>
<summary><b>点开看完整 prompt（可直接复制）</b></summary>

你是一个熟悉 Windows 底层开发的工程师，擅长用 Python `ctypes` 直接调用系统 DLL。
请帮我做一个 **Windows 10/11 上的无线外设电量小工具**，要求如下。

## 一、硬性约束

1. **零第三方依赖**：只用 Python 标准库 + `ctypes`（GUI 用 `tkinter`）。
   不要用 hidapi、pystray、Pillow、pywin32。
2. **三种形态**：
   - 简洁面板：只显示我这两台设备的两张卡片（大号百分比 + 进度条 + 数据来源）。
   - 托盘常驻：通知区域两个图标，图标内容就是电量数字。
   - 完整调试版：列出所有 HID 设备/接口，能转储 Feature Report、探测 Report ID、
     试发命令、手动标定协议。
3. **托盘交互**：右键图标 → 直接打开/前置简洁面板（已开则不重复开）；左键 → 立刻刷新一次；
   悬停 tooltip 显示"设备名：电量（更新时间）"。
4. **低 CPU**：用 `SetTimer` 驱动刷新（默认 60 秒，可调 30 秒~30 分钟），
   空闲时不轮询、不 sleep 循环；读取放后台线程，界面不卡。
5. **开机自启**：做成「启动」文件夹里的快捷方式（`.lnk`），
   这样任务管理器 →「启动」标签里能直接看到、能启用/禁用。
   不要用注册表 Run（虽然也能被任务管理器识别，但在启动文件夹里更直观、更容易管理）。
   快捷方式目标是 `pythonw.exe` + 脚本路径，**不能弹黑窗**。
6. **桌面入口用软连接**：桌面放一个指向项目目录的目录链接 + 指向启动脚本的文件链接，
   不要复制脚本。目录优先真符号链接，没有管理员/开发者模式时降级用 junction（`mklink /J`），
   文件降级用硬链接（`os.link`）。
7. **不写任何日志文件**：只保留 `--debug` 参数时的控制台输出。
8. 关闭托盘时进程必须真正退出，**不能留僵尸进程**（详见"已知的坑"）。

## 二、要读的两台设备

| 设备 | VID:PID | 说明 |
|---|---|---|
| ATK / VXE 无线鼠标 | `373B:1216` | 2.4G NANO 接收器 |
| DARKRIM SHADOW 耳机 | `3654:6901` | 杰理（Jieli）方案 dongle |

## 三、已验证的协议（直接照抄，不用再逆向）

### 1) ATK / VXE 鼠标（Nordic 方案）

- 接口：usage page `0xFF05`，输入 64 字节 / 输出 64 字节，**没有 Feature Report**。
- Report ID：`0x08`（即报文首字节）。
- 请求（64 字节，后面补 0）：

  ```
  08 7D 72 02 00 01 07 01 00 ... 00
  ```

- 回复校验：`resp[1] == 0x72 and resp[5] == 0x07`，**电量 = resp[7]**。
- 收不到回复通常是因为鼠标在休眠，提示用户"动一下鼠标"。

### 2) DARKRIM 耳机（杰理 JL_RCSP 私有协议）

- 接口：VID `0x3654`，65 字节报文，**无 Report ID**（首字节就是 `0x00`）。
- 帧格式：

  ```
  00 FE <seq> <10|11> 00 <02|03> <分片> <more> <len_LE16> <TLV 载荷> <CRC_BE16> 00...
  ```

- **CRC = CRC16-CCITT-FALSE（poly 0x1021, init 0xFFFF），
  覆盖 `帧[1 : 10+len]`，大端存放在 `帧[10+len]`、`帧[11+len]`。**
- 查询 = 把 TLV 长度置 0 发出去。TLV 类型：
  `0x01`=状态/电量、`0x02`=设备名、`0x03`=EQ、`0x04`=dongle 固件、
  `0x05`=耳机固件、`0x06`=状态码、`0x0B`=地址。
- 读电量：发 `TLV 0x01`（长度 0），回复里 TLV `0x01` 的第一个字节就是电量百分比。
- 可选信息：TLV `0x02` 给设备名（"DARKRIM SHADOW"）、`0x04`/`0x05` 给固件版本字符串。
- 耳机没开机 / 没连上时，dongle 不回复任何数据 —— 要给出明确提示。

### 3) 兜底（换设备时用）

优先级：标准 HID 电量字段（Generic Device Controls `0x0006/0x0020` Battery Strength）→
厂商协议表（Endgame `0x3367`、VAXEE `0x3057`、Nordic `0x1915`）→
罗技 HID++ 2.0（特性 `0x1000/0x1004/0x1001`）→ 监听 Input Report →
手动标定（把 Report ID / 电量字节下标 / 倍率存成 JSON）。

## 四、已知的坑（务必规避）

1. **绝对不要在同一 HID 句柄上"阻塞 ReadFile + 并发 WriteFile/IOCTL"** ——
   实测会直接杀掉进程（连 Python 异常栈都没有）。
   正确做法：用独立的、带 `FILE_FLAG_OVERLAPPED` 的读句柄 + 事件超时 + `CancelIoEx`。
2. **系统独占的顶层集合**（鼠标/键盘/笔/触摸屏）只能用 `dwDesiredAccess=0` 打开，
   能读属性和 Feature Report，但不能发指令。
3. **销毁托盘窗口后必须 `PostQuitMessage(0)`**（在 `WM_DESTROY` 里发）。
   只调 `DestroyWindow` 会留下"窗口没了、图标也没了、但进程还活着"的僵尸进程，
   它还占着单实例锁 → 之后再也启动不起来，而且 `pythonw` 没有控制台，用户看不到任何报错。
4. **Tkinter 不是线程安全的**：后台线程不要直接调 `root.after()`，
   用 `queue.Queue` 把结果交给主线程，主线程用 `after(100, pump)` 取。
5. **托盘图标不要"删了再加"**：`NIM_DELETE` 删掉的图标，用 `NIM_MODIFY` 是改不回来的，
   必须重新 `NIM_ADD`。另外不做 DPI 声明的话图标会被系统缩放得发糊（要 `SetProcessDPIAware`）。
6. **创建 .lnk 用纯 ctypes**：`CoCreateInstance(CLSID_ShellLink)` → `IShellLinkW` →
   `QueryInterface(IPersistFile)` → `Save()`。vtable 下标：
   `SetPath=20 SetArguments=11 SetWorkingDirectory=9 SetDescription=7 SetIconLocation=17`、
   `GetPath=3 GetArguments=10 GetWorkingDirectory=8`；`Load=5 Save=6`。
   GUID 字符串要用 `split("-", 3)` 解析（最后一节里还有连字符）。
7. **别让常驻程序"自动纠正"用户设置**：托盘只应当**读**开机自启的真实状态，
   绝不能因为读到一次不一致就替用户删/建启动项。

## 五、验收标准

1. `python my_devices.py --once` 能打印两行电量（鼠标 xx%、耳机 xx%）。
2. 简洁面板里两张卡片显示正确百分比，颜色随电量变化（≥60 绿 / 30–59 黄 / <30 红）。
3. 任务管理器 →「启动」标签里能看到「电量托盘」，可直接启用/禁用，
   且与界面里的「开机自启」勾选框状态一致。
4. 桌面上是链接（不是副本）：指向项目目录的目录链接 + 指向启动脚本的文件链接。
5. 项目目录里**不产生任何日志文件**；`--debug` 时才有控制台输出。
6. 连续启停托盘 3 次正常；退出后无残留进程、无残留托盘图标。
7. 空闲时 CPU 占用接近 0（实测 75 秒内 < 0.5 秒 CPU）。

</details>

## 环境要求

- Windows 10 / 11
- Python 3.10+（需要 `tkinter`，官方安装包默认自带）

## 目录说明

| 文件 | 说明 |
|---|---|
| `hid_win.py` | HID 底层：枚举接口、Feature Report 读写、异步 Input Report、字段解析 |
| `battery.py` | 多策略电量读取 + 厂商协议表 + 手动标定 |
| `darkrim_proto.py` | DARKRIM 杰理方案私有协议（帧构造 / CRC / TLV 解析） |
| `bt_battery.py` | 蓝牙耳机 HFP 电量（未公开 PnP 属性） |
| `my_devices.py` | **主界面**（简洁面板） |
| `tray_app.py` | 托盘程序（`Shell_NotifyIconW` + `SetTimer`，空闲几乎不占 CPU） |
| `tray_common.py` | 配置、开机自启、进程间消息 |
| `win_icon.py` | 点阵数字 → ICO → HICON（图标就是电量数字） |
| `win_link.py` | 软连接：符号链接 / 目录 junction / 硬链接，按权限自动降级 |
| `win_shell.py` | 已知文件夹路径 + 用 ctypes COM 创建 `.lnk` |
| `app.py` | 完整调试版界面 |
| `PROMPT.md` | 把整个项目整理成一份可复用的提示词 |

## 两个值得一提的实现细节

1. **同一 HID 句柄上并发「阻塞读 + 写」会直接杀掉进程**（连异常栈都没有）。
   正确做法是独立的 `FILE_FLAG_OVERLAPPED` 读句柄 + 事件超时 + `CancelIoEx`。
2. **销毁托盘窗口后必须 `PostQuitMessage(0)`**。只调 `DestroyWindow` 会留下
   「窗口和图标都没了、但进程还活着」的僵尸进程，它占着单实例锁，导致之后再启动都没反应。

更多坑见 [PROMPT.md](https://github.com/yszyszysz233/2.4G-battery-viewer/blob/main/PROMPT.md)。

## 隐私

- **不联网**：没有任何 http / socket / urllib / 遥测调用，所有读取都在本地 HID 层完成。
- **不写日志**：默认不产生任何日志文件；只有 `--debug` 时才往控制台打印。
- **不上传**：设备序列号、地址等信息只在内存里用，不落盘。

## 说明

私有协议部分是通过逆向厂商软件 + 抓包分析得到的，仅供学习与个人使用。

---

## 本仓库改动了什么（Rust 重写版）

这个仓库 fork 自 [yszyszysz233/2.4G-battery-viewer](https://github.com/yszyszysz233/2.4G-battery-viewer)。上游是纯 Python + ctypes 的版本；本仓库保留「纯本机、不联网、不写日志、零第三方 Python 依赖」的思路，但把外壳和系统集成整体重写，并替换了适配设备。具体改动：

### 1. 外壳：Python/tkinter → Rust 原生 Win32

- 面板、托盘、通知、单实例全部由 Rust 实现（Win32 + GDI+ 自绘，单个 exe 约 490 KB），不再依赖 tkinter / pystray / Pillow。
- Python 侧只保留 HID 读取与后台服务：Rust 通过管道启动 `my_devices.py --service --interval 2`，stdout 走 JSON-lines（`ready` / `state` / `response`），界面不阻塞。
- 安装包自带 Python 3.13 embeddable 运行时，用户机器**不用装 Python**。

### 2. 界面：Material 风格浅色小面板（446×627）

- 淡紫灰画布、近白卡片、单一深靛主色、大圆角、无阴影；大标题 + 靛蓝状态卡 + 两张白色大数字卡 + 白色设备列表卡 + 底部胶囊导航（立即刷新 / 提醒 / 自启 / 隐藏）。
- 关闭窗口只是隐藏到托盘；托盘右键「退出」和面板右上角电源图标都能真正退出。

### 3. 电量刷新与托盘

- 固定**每 2 秒**自动刷新（上游是 `SetTimer` 60 秒可调），面板与托盘同步。
- 托盘从「每台设备一个数字图标」改为**单个图标**，显示所有设备里最低的电量（≥60% 深靛 / 30–59% 琥珀 / <30% 红），悬停 tooltip 列出每台设备。

### 4. 低电量通知（新增）

- 电量跌破 **20% / 10%** 时弹 Windows 通知：标题「<设备全名> 电量不足」，正文写设备全名、鼠标/键盘、剩余电量与阈值；同一阈值同一放电周期只提醒一次，充电时清除。
- 通过 AUMID（`WirelessBattery.Desktop`）+ 开始菜单快捷方式注册应用身份，通知/任务管理器显示「Wireless Battery」而不是 exe 名或未知应用。

### 5. 适配设备替换

| 设备 | VID:PID | 读取方式 |
|---|---|---|
| 罗技 G PRO X SUPERLIGHT 2 SE | `046D:C547` | LIGHTSPEED 接收器，HID++ 2.0 特性 `0x1004`，读真实百分比 + 充电状态 |
| 瓦尔基里 Valkyrie VK75 | `05AC:024F` | 2.4G 接收器，厂商接口 `FF60:0061`，私有协议（33 字节、report id `0x00`、CRC 校验） |

上游的 ATK/VXE 鼠标与 DARKRIM SHADOW 耳机读取逻辑未合入本仓库；报文格式与 `PROMPT.md` 里的方法论仍可参考。

### 6. 系统集成

- 进程优先级可选「低 / 低于正常 / 中（正常）」，**最高只到「中」**，Rust 外壳与 Python 后端同步应用。
- 开机自启写「启动」文件夹快捷方式（任务管理器可见）；单实例；托盘/任务栏图标走 Per-Monitor-V2 DPI。
- 快捷键方式：桌面快捷方式「Wireless Battery.lnk」，AUMID 注册后任务栏/通知显示统一应用名。

### 7. 分发与构建（新增）

- **安装包**：`WirelessBattery-<version>-win64-setup.exe`（NSIS per-user，免管理员，默认装到 `D:\Programs\WirelessBattery`，可选开机自启，可在「设置 → 应用」卸载）。
- **便携版**：`WirelessBattery-<version>-win64.zip`，解压即用；附 `SHA256SUMS`。
- 源码构建：`pack.ps1`（Rust GNU 工具链，不需 MSVC/MinGW）→ `release.ps1`（安装包 + 便携 zip + SHA256SUMS）；GitHub Actions 在 `v*` tag 时自动构建并发 Release。
- 资源由 `tools/embed_resources.py` 通过 `UpdateResourceW` 写入（UTF-16，中文不乱码，替代 windres）。

### 8. 与本仓库配套的文件

- Rust 源码：`tray-app/src/`（main / window / tray / backend / theme / settings / priority / state / gdiplus / win32 / util）
- Python 后端：`my_devices.py`、`protocols.py`、`hid_core.py`、`win32_lnk.py`、`win32_autostart.py`、`win32_links.py`
- 安装包与构建：`installer/wireless-battery.nsi`、`tools/build_installer.ps1`、`pack.ps1`、`release.ps1`
- 截图：`docs/panel.png`、`docs/notification.png`、`docs/notification-10.png`、`docs/tray.png`

### 9. 许可证

上游没有 LICENSE 文件（默认版权保留，并非 MIT/GPL）。本仓库**不设统一 LICENSE**，派生关系与版权说明见 [NOTICE](NOTICE)；使用、修改、再分发前请先联系上游作者确认许可。
