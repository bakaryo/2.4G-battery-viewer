# 新仓库方案：把 Rust 重写版发布到 GitHub

> 状态：方案稿（用户确认后执行推送）
> 日期：2026-12-06
> 本地项目：`D:\Workbench\01-desktop-apps\wireless-battery`（Windows 11，Rust 原生外壳 + Python HID 服务，版本 2.1.0）
> 上游：https://github.com/yszyszysz233/2.4G-battery-viewer
> 目标仓库：https://github.com/bakaryo/2.4G-battery-viewer（fork 尚未创建，待用户授权后 `gh repo fork` 创建）

## 0. 结论（TL;DR）

1. **在 `bakaryo` 账号下创建 fork（`bakaryo/2.4G-battery-viewer`）当主仓库发布**，保留 GitHub 的 fork 关系——上游链接、署名、提交历史天然可见。
2. **直接推 fork 的 `main`，不建功能分支**：保留上游 git 历史，在 fork `main` 最新提交（`f0e983e8`）之上叠加一个「Rust 重写」commit，普通 **fast-forward push**；tag `v2.1.0` 打在这个 commit 上，Release 从 `main` / tag 发布。
3. **不涉及参考 fork 上的旧设备分支**：`feat/selectable-devices-gpw2-s99-x9` 只作为「上一轮设备适配尝试 / PR 风格参考」，不在本仓库新建的 fork 里，本方案不触碰、无需处理。
4. **许可证按已确认的保守做法**：上游无 LICENSE（默认版权保留），本仓库**不添加统一 LICENSE**，只用 `NOTICE` + README「上游与致谢」说明派生关系；**不向上游开 issue 或邮件索取许可证**。
5. `NOTICE`、README 致谢段、`.gitignore`、本文档已落地；`release.ps1`、`.github/workflows/build.yml` 与 NSIS 安装器已实现并本地验证（便携 zip + 安装包 + SHA256SUMS 全部产出）。
6. **Release 资产**：`WirelessBattery-2.1.0-win64-setup.exe`（主资产，NSIS per-user 安装包：无需管理员、默认 `D:\Programs\WirelessBattery`（有 D 盘时）、安装向导可改目录或 `/D=` 指定、可选开机自启、带卸载入口）+ `WirelessBattery-2.1.0-win64.zip`（便携版）+ `SHA256SUMS`；产物统一在 `dist\release\`。
7. **推送由主 agent 执行，本机目前没有 GitHub 凭据**；需要用户提供 PAT / SSH key / `gh auth login` 授权（详见 §7）。

## 1. 仓库定位与分支策略

### 1.1 已核实的事实（2026-12-06，GitHub API）

| 项 | 上游 `yszyszysz233/2.4G-battery-viewer` | 目标仓库 `bakaryo/2.4G-battery-viewer`（待创建） |
|---|---|---|
| 性质 | 原始仓库（非 fork） | 目标：GitHub fork（尚未创建，发布前用 `gh repo fork` 创建） |
| 默认分支 | `main` | `main`（创建后默认） |
| 默认分支提交 | `f0e983e8` | 创建后由 GitHub 从上游复制，指向 `f0e983e8` |
| 其它分支 | — | 新 fork 只有 `main`；上一轮设备适配尝试的 `feat/selectable-devices-gpw2-s99-x9` 在参考 fork 上，与本仓库无关、无需处理 |
| Star / Fork | 307 / 30 | 0 / 0（新 fork） |
| LICENSE | **无**（`license: null`） | 无 |
| 语言/形态 | Python；纯 `ctypes` + `tkinter`，零第三方依赖 | 同上游 |
| 支持设备 | ATK/VXE 鼠标（`373B:1216`）、DARKRIM SHADOW 耳机（`3654:6901`） | Rust 重写版：Logitech GPW2（`046D:C547`）/ Valkyrie VK75（`05AC:024F`）；新 fork 只有 `main`，不含上游外的设备分支 |

### 1.2 推荐做法（已确认）：直接推 main，保留上游历史

**做法**

1. 新建 fork 的 `main` 由 GitHub 从上游复制（默认指向 `f0e983e8`）。把重写内容作为**一个普通 commit 叠加在 `f0e983e8` 之上**（parent 就是上游最新提交），`git push fork main` 是 **fast-forward push**，不需要 force。
2. 不建 `feat/rust-native` 之类的功能分支；fork 的默认分支 `main` 即最新版。
3. tag `v2.1.0` 打在这个重写 commit 上；Release 从 `main` / tag 发布。
4. 参考 fork 上的 `feat/selectable-devices-gpw2-s99-x9` 与本仓库无关（不合并、不复用、不删除）；本仓库新建的 fork 只包含 `main`。

**优点**

- fork 关系、上游提交历史、GitHub 的 `forked from` 标注完整保留。
- 上游历史作为基线，「基于上游重写」在 git 记录里可查，NOTICE/README 的署名更有依据。
- 默认分支即最新版，访客和下载者不需要切分支。
- 普通 fast-forward push，不需要 force、不改写远端历史。
- 以后若要给上游提 PR，随时可从该 commit 新建分支开 PR，不依赖长期存在的功能分支。

**注意**

- 本地必须基于上游历史构建：`git fetch upstream main` 后以 `upstream/main` 为 parent 提交（本任务已按此方式准备好仓库）。
- 上游以后更新时，`main` 上的重写 commit 会与上游新提交分叉；同步方式是 `git fetch upstream && git rebase upstream/main`（或 merge），冲突量取决于上游改动，这是保留历史的正常代价。

### 1.3 不推荐：孤立历史 / force 覆盖 main

**做法**：用 `git init` 或 `--orphan` 造一个全新孤立历史，`git push --force` 覆盖 fork 的 `main`。

**缺点**

- 丢失上游提交历史；GitHub 上虽仍显示 fork 关系，但对比失去基线，「基于上游」只能靠 NOTICE 文字说明。
- 必须 force 改写远端 main，不可逆、易误伤，以后同步/协作都更麻烦。
- 无法从 git 记录追溯「相对上游改了什么」；tag/Release 也悬在孤立历史上。

**结论**：只有确定彻底脱离上游、且明确接受丢失历史时才考虑；本项目不采用。

### 1.4 对比与结论

| 维度 | 直接 main + 保留上游历史（推荐） | 孤立历史覆盖 main |
|---|---|---|
| fork 关系/署名 | 完整保留（含上游提交记录） | fork 关系在，历史基线丢失 |
| 默认分支展示 | 最新版 | 最新版 |
| 推送方式 | 普通 fast-forward | 需要 `--force` |
| 与上游同步 | `rebase upstream/main`，可控 | 基本无法同步 |
| 追溯改动 | 可 diff 上游基线 | 只能看 NOTICE 文字 |
| 回滚成本 | 低（revert 该 commit / 删 tag） | 高（要重写远端历史） |

**建议：采用「直接 main + 保留上游历史」。**（用户已确认）fork 上代码已与上游完全不同，功能分支没有价值；但把重写 commit 接在上游历史之上，能让 fork 关系、上游记录和 NOTICE 署名都有据可查，且推送只是普通 fast-forward，最安全。

## 2. 开源合规 / 许可证

### 2.1 现状与风险

- 上游仓库**没有 LICENSE 文件**（GitHub API `license: null`）。按版权法默认规则：**版权保留（All rights reserved）**，并没有以 MIT / GPL / Apache 等任何许可证授权。
- 在 GitHub 上公开 fork、查看、按 GitHub 服务条款 fork 是平台机制允许的；但「公开发布衍生代码 / 二进制」在严格意义上需要版权人许可。
- 因此**不能**擅自给上游代码套 MIT/GPL，也不能在 README 里写「本项目使用 MIT 许可证」。

### 2.2 已确认的做法（用户确认，保守方案）

1. **不添加统一 LICENSE 文件**（既不给上游代码套许可证，也不对衍生作品整体做无权限授权）。
2. 用 **`NOTICE`** 说明：上游项目名/链接、fork 关系、上游无 LICENSE、原始版权归原作者 yszyszysz233、本仓库做了哪些改动。
3. README 写「说明」（上游无 LICENSE、本仓库不加统一 LICENSE、需联系原作者）与「上游与致谢」两处，并指向 `NOTICE`。
4. **不向上游开 issue、不邮件索取许可证**——这是用户已确认的决定，不列为待办。
5. **本仓库新增的 Rust 外壳/重写代码暂不单独声明许可证**（避免与上游权利边界混淆；等上游授权情况明确后再定）。
6. 发布物（zip / Release）中带上 `NOTICE`；不做商业推广、不宣称官方授权。

### 2.3 后续如果情况变化

- 如果上游作者**主动补了 LICENSE**（例如 MIT）：按作者选择的许可证更新 `NOTICE`，可以在仓库补对应 LICENSE，并在 README 说明。
- 如果作者明确书面授权：在 `NOTICE` 记录授权范围，再决定是否给本仓库原创部分加许可证。
- 如果收到作者异议：立即下架 Release、把仓库转私有/删除 fork，并按作者要求处理。**风险由用户已知悉并接受。**

## 3. 贴上原项目（README 与 NOTICE）

### 3.1 README（由 lead 按上游风格重写，已落地）

README 已按上游 README 的风格/结构重写，包含：

- 顶部「⚠️ 只支持这两台设备」警示 + 设备表，并链接「用 prompt 做一份你自己的」（引用上游 PROMPT.md 的思路）；
- 功能表、安装（Releases 安装包 / 源码构建）、使用、目录说明、两个实现细节、隐私、与上游的差异、卸载、数据位置、已知说明；
- 文末「## 上游与致谢」：上游链接 + 本仓库 fork 链接（`bakaryo`），并说明本仓库是它的 Rust 重写 / 衍生版本；
- 「## 说明」小节写明上游无 LICENSE（默认版权保留）、本仓库不加统一 LICENSE、详见 `NOTICE`。

### 3.2 差异表（README「与上游的差异」已写，方案备查）

| 方面 | 上游 | 本仓库 |
|---|---|---|
| 外壳 | Python + tkinter 面板，ctypes 托盘 | Rust 原生 Win32 + GDI+ 自绘外壳 |
| 界面 | 简洁面板（两张卡片） | Material 风格浅色紧凑面板（446×627） |
| 刷新 | `SetTimer` 驱动，默认 60 秒可调 | 固定每 2 秒实时刷新 |
| 托盘 | 每台设备一个数字图标 | 单个图标，徽章显示全部设备最低电量 |
| 通知 | 无低电量阈值提醒 | 20% / 10% Windows 通知（带设备全名） |
| 设备 | ATK/VXE 鼠标、DARKRIM SHADOW 耳机 | Logitech G PRO X SUPERLIGHT 2 SE、Valkyrie VK75 |
| 分发 | 源码运行（需自装 Python 3.10+） | exe 安装包（per-user，无需管理员）/ 便携目录，自带 Python 3.13 运行时 |
| 构建 | 无 | `pack.ps1` / `release.ps1` / GitHub Actions |

### 3.3 与上游 README 语气的关系

上游 README 明确写「你的设备不在这两行里？别硬改这个仓库」，鼓励用 prompt 自己重做一份。本仓库正是这个思路的产物：**不是硬改上游仓库**，而是独立重写并明确标注来源；fork 关系与 NOTICE 一起把「从哪来、改了什么」说清楚，避免被误认为官方版本。

### 3.4 现有 `docs/PULL_REQUEST.md` 的注意点

该文档是上一轮「给上游提 PR」的草稿，原本写着「上游是 Electron 前端 + Python 后端」——与事实不符（上游是**纯 Python + tkinter + ctypes、零第三方依赖**，Electron 是项目上一版的外壳）。本次已把该句修正为「项目上一版是 Electron」，其余内容仍是 PR 草稿，使用前按需更新。

## 4. 仓库结构：进 git / 不进 git

### 4.1 进 git（源码与工程文件）

| 路径 | 说明 | 约大小 |
|---|---|---|
| `README.md` / `NOTICE` / `.gitignore` | 说明、来源与版权、忽略规则 | 30 KB |
| `my_devices.py` / `protocols.py` / `hid_core.py` | Python 服务入口、协议、HID 枚举读写 | 85 KB |
| `win32_lnk.py` / `win32_autostart.py` / `win32_links.py` | 快捷方式 / 自启 / 应用身份 | 25 KB |
| `pack.ps1` / `install.ps1` / `uninstall.ps1` / `release.ps1` | 构建、安装、卸载、发布打包（`release.ps1`：pack → 便携 zip → NSIS 安装包 → SHA256SUMS，产物在 `dist\release\`） | 15 KB |
| `installer/wireless-battery.nsi`、`tools/build_installer.ps1` | NSIS per-user 安装器脚本 + `makensis` 构建脚本（产物 `dist\installer\...-setup.exe`） | 9 KB |
| `tray-app/`（`Cargo.toml`、`Cargo.lock`、`build.rs`、`src/*.rs`、`assets/`、`vendor/libgdiplus.a`） | Rust 外壳源码；`Cargo.lock` 锁定依赖，`vendor/libgdiplus.a`（约 508 KB）是 GNU 目标链接 GDI+ 必需的导入库 | ~620 KB |
| `tools/embed_resources.py` | 免 windres 写图标/manifest/版本信息 | 7 KB |
| `assets/app.ico` / `assets/make_icon.ps1` | 应用图标与生成脚本 | 20 KB |
| `docs/*.png`（panel / tray / notification / notification-10 / icon） | README 截图 | ~380 KB |
| `docs/NEW_REPO_PLAN.md`、`docs/PULL_REQUEST.md` | 方案与 PR 草稿 | 30 KB |
| `.github/workflows/build.yml` | CI 构建 + Release | 3 KB |

**预计入库总量：约 1.2 MB**（以 `git ls-files` 实测为准），没有大二进制、没有 20 MB 运行时。

### 4.2 不进 git（已在 `.gitignore`）

| 路径 | 原因 |
|---|---|
| `runtime/` | 20 MB Python 3.13 embeddable 运行时；改由 CI / 本地从 python.org 下载 |
| `dist/` | 构建产物：`dist\WirelessBattery\`、`dist\release\`（便携 zip / setup.exe / SHA256SUMS）、`dist\installer\`、git bundle；全部忽略 |
| `app/` | `install.ps1` 的项目内安装副本 |
| `build/` | 本地/CI 解压 Python embeddable 的临时目录 |
| `tray-app/target/` | Rust 构建缓存（几百 MB，可删） |
| `__pycache__/` / `*.pyc` / `*.pyo` | Python 字节码 |
| `.tools/` | 本机工具链说明/临时文件 |
| `data/` / `*.log` | 本机数据与日志 |
| `*.zip` / `*.bundle` | 发布压缩包与离线 bundle |
| NSIS 编译器与安装器中间产物 | `makensis` 缓存在仓库外（`D:\tools\nsis` 或 CI 临时目录），安装包产物在 `dist\` 下，均不入库 |

### 4.3 Python 运行时获取方式

- 本地：项目已有 `runtime\python`（Python 3.13.14 embeddable）则直接复用；换机器时把 embeddable zip 解压到 `build\python-embed`，`pack.ps1` 会复制到 `runtime\python`。
- CI：`build.yml` 固定下载 **Python 3.13.9** embeddable，解压到 `runtime/python` 后直接构建（见 §5）。
- 两个版本都只用标准库，功能一致；如需统一版本，改 `build.yml` 里的 `$version` 即可。
- 重点：**永远不要把 `runtime/` 提交进 git**；换机器构建时重新下载即可。

## 5. GitHub Actions 构建

### 5.1 触发条件

| 事件 | 行为 |
|---|---|
| push tag `v*` | 构建 Rust（GNU）+ 便携 zip + NSIS 安装包 + `SHA256SUMS`，上传 artifact 并自动创建 GitHub Release |
| 手动 `workflow_dispatch` | 手动触发一次完整构建（发布前自检用，不创建 Release） |

**当前只在 tag 与手动触发时构建**：避免日常提交消耗 Windows runner 分钟数；如果需要每次 push `main` 都构建，可在 `build.yml` 的 `on.push` 里加 `branches: [main]`（由 CI 负责人决定，本次不改）。

### 5.2 构建步骤（`.github/workflows/build.yml`）

1. `actions/checkout@v4`（只跑 tag 与手动触发，默认浅克隆即可）。
2. 安装 Rust GNU 工具链：`rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal`，并设为默认（`windows-latest` 自带 rustup，默认是 MSVC 目标；本项目依赖 GNU 目标的 rust-lld + vendored GDI+ 导入库，不需要 MSVC/MinGW）。
3. 准备嵌入式 Python 运行时：固定下载 **Python 3.13.9** embeddable（`https://www.python.org/ftp/python/3.13.9/python-3.13.9-embed-amd64.zip`），解压到 `runtime/python`。
4. 下载便携 NSIS 3.0.4.2（electron-builder-binaries 的 7z 包），用 runner 自带的 7z 解压，写入 `NSIS_MAKENSIS` 环境变量。
5. 运行 `release.ps1`：`pack.ps1`（cargo build + 组装 `dist\WirelessBattery` + 写 exe 资源 + 复制 `NOTICE`）→ 便携 zip → NSIS 安装包 → `dist\release\SHA256SUMS`。
6. `actions/upload-artifact@v4` 上传 `dist/release/*`（artifact 名 `WirelessBattery-windows-x64`）。
7. tag 时 `softprops/action-gh-release@v2` 创建 Release，上传 `dist/release/*`（setup.exe / 便携 zip / SHA256SUMS），开启自动 release notes（`generate_release_notes: true`）。

### 5.3 关键配置

- `permissions: contents: write`（创建 Release 需要）。
- **只在 tag 与手动触发时构建**，避免日常提交消耗 Windows runner 分钟数。
- 脚本统一用 `powershell -NoProfile -ExecutionPolicy Bypass -File ...` 调用，避开执行策略问题；`release.ps1` / `pack.ps1` / `install.ps1` / `tools/build_installer.ps1` 均以 UTF-8 BOM 保存（Windows PowerShell 5.1 读取无 BOM 中文脚本会按 ANSI 解码、直接语法错误——本地已踩过这个坑）。
- CI 首次在 fork 上跑：GitHub 对 fork 可能默认禁用 Actions，需要在仓库 **Actions** 页点「I understand my workflows, go ahead and enable them」。

### 5.4 本地验证方式（无需 Actions）

- 已本地验证（2026-12-06）：`powershell -ExecutionPolicy Bypass -File release.ps1` 产出 `dist\release\WirelessBattery-2.1.0-win64-setup.exe`（9.09 MB）、`WirelessBattery-2.1.0-win64.zip`（10.75 MB）、`SHA256SUMS`（两条哈希，校验一致）。
- 安装包已真机验证：NSIS 静默安装成功（安装目录含 `NOTICE`），桌面/开始菜单/自启快捷方式、AUMID、HKCU 卸载项正确，应用能启动且托盘 `added=true`；卸载后目录、快捷方式、注册表全部清干净。
- CI 完整链路只能在首次 tag / 手动触发时最终验证；建议先手动跑一次 build workflow 看绿色，再推 tag。

## 6. Release 方案

### 6.1 tag 与资产

- **tag**：`v2.1.0`（annotated tag，与 `tray-app/Cargo.toml` 的 `version = "2.1.0"` 一致）。
- **资产（都在 `dist\release\`，主次顺序）**：
  - **`WirelessBattery-2.1.0-win64-setup.exe`（主资产，开箱即用，约 9.09 MB）**：NSIS **per-user** 安装包，`RequestExecutionLevel user`，**不需要管理员权限**；默认装到 `D:\Programs\WirelessBattery`（存在 D: 盘时），否则 `%LOCALAPPDATA%\Programs\WirelessBattery`；安装向导可改目录，也支持 `/D=<目录>`；可选「开机自动启动」组件；写 HKCU 卸载项（设置 → 应用 里可见），安装目录内 `Uninstall.exe` 可卸载。内置 Python 运行时，用户无需另装 Python。
  - `WirelessBattery-2.1.0-win64.zip`（约 10.75 MB）：便携版，zip 根目录直接是程序文件，解压后双击 `WirelessBattery.exe` 即可运行（需要快捷方式/开机自启用上方的安装包）。
  - `SHA256SUMS`（`dist\release\SHA256SUMS`，`sha256sum` 兼容格式：`<hash>  <filename>`），包含 setup.exe 与 zip 两条。
  - GitHub 自动附带的 `Source code (zip/tar.gz)`。
- 便携 zip 共 43 个条目：`WirelessBattery.exe` + 6 个 Python 源码 + `assets/app.ico` + `runtime/python/`（34 个文件）+ `NOTICE`；`NOTICE` 也会随安装包装进安装目录。

### 6.2 手动发布命令（CI 不可用时的兜底）

~~~powershell
# 先推送 tag，再手动建 Release（若 Actions 已启用，通常不需要手动这一步）
git tag -a v2.1.0 -m "Wireless Battery v2.1.0"
git push fork v2.1.0

gh release create v2.1.0 `
  dist/release/WirelessBattery-2.1.0-win64-setup.exe `
  dist/release/WirelessBattery-2.1.0-win64.zip `
  dist/release/SHA256SUMS `
  --repo bakaryo/2.4G-battery-viewer `
  --title "Wireless Battery v2.1.0" `
  --generate-notes
~~~

> 注意：tag 要打在 `main` 的重写 commit 上（本地已创建 `v2.1.0`）。若 Actions 已启用，推 tag 会自动建 Release；手动兜底时用上面的 `gh release create`。

### 6.3 Release notes 模板

~~~markdown
## Wireless Battery v2.1.0

Rust 原生重写版首个公开版本。基于上游 [yszyszysz233/2.4G-battery-viewer](https://github.com/yszyszysz233/2.4G-battery-viewer) 重写/衍生，来源与版权说明见仓库内 NOTICE。

### 改动
- Rust 原生 Win32 外壳（不依赖 Electron/Node），Python 仅作为 HID 读取服务
- Material 风格浅色紧凑面板（446×627），每 2 秒实时刷新
- 单托盘图标显示全部设备最低电量；20% / 10% Windows 低电量通知（带设备全名）
- 提供 NSIS per-user 安装包（无需管理员）与便携 zip，自带 Python 3.13 运行时，安装包内置卸载入口
- 适配 Logitech G PRO X SUPERLIGHT 2 SE（046D:C547）与 Valkyrie VK75（05AC:024F）

### 验证
- pack.ps1 构建通过；真机读取 GPW2 / VK75，实时刷新与休眠回退正常
- 20% / 10% 通知端到端验证；单托盘、单实例、AUMID 应用身份正常
- Windows 11 x64；详见 docs/PULL_REQUEST.md「验证」段

### 已知限制
- 仅适配 GPW2 / VK75；有线与蓝牙电量未验证
- 高缩放比例（125%/150%）未逐一回归；仅 Windows 10/11 x64
- 上游无 LICENSE：本仓库不提供统一许可证，再分发前请先联系原作者

### 安装
1. 下载 `WirelessBattery-2.1.0-win64-setup.exe` 双击安装：per-user、无需管理员；默认装 `D:\Programs\WirelessBattery`（有 D 盘时），可改目录；可选开机自启；卸载走「设置 → 应用」或安装目录 `Uninstall.exe`
2. 或下载便携版 `WirelessBattery-2.1.0-win64.zip` 解压（zip 根目录即程序文件），直接运行 `WirelessBattery.exe`
3. 校验：`certutil -hashfile <文件> SHA256`，与 `SHA256SUMS` 对比
~~~

### 6.4 发布前检查清单

- [ ] 安装包在**普通用户**下双击可装（`RequestExecutionLevel user`，不弹 UAC），默认目录与 `/D=` 自定义目录都正常
- [ ] 安装包可选开机自启；安装后「设置 → 应用」有卸载项，卸载后目录/快捷方式/HKCU 注册表清干净
- [ ] 便携 zip 能解压运行（根目录即程序文件），exe 双击可启动
- [ ] 发布资产包含 `NOTICE`（安装目录 / zip 内）与 `runtime/python/LICENSE.txt`
- [ ] `SHA256SUMS` 与 setup.exe、zip 的实际哈希一致
- [ ] Release 正文里的版本号与 tag、Cargo.toml 一致
- [ ] 确认没有把 `runtime/`、`dist/`、`app/`、`dist\installer\` 提交进 git
- [ ] 确认推送只涉及本仓库 `main` 与 tag `v2.1.0`（不涉及其它仓库/分支）

## 7. 推送步骤（用户/主 agent 执行；本机目前无凭据）

### 7.1 前置：凭据

本机现在**没有 GitHub 凭据**，以下任选一种，建议用户在推送前完成：

1. **gh CLI 登录（推荐）**：`gh auth login`（浏览器 device code，或粘贴 PAT），然后 `gh auth setup-git` 让 git 使用 gh 的凭据。
2. **PAT + Git Credential Manager**：创建 fine-grained PAT（仓库 `bakaryo/2.4G-battery-viewer`，权限 **Contents: Read and write**，可选 **Metadata: Read**）或 classic PAT（勾 `repo`）；首次 `git push` 弹出凭据窗口时用户名填 `bakaryo`、密码填 PAT。
3. **SSH key**：把公钥加到 GitHub 账号，remote 用 `git@github.com:bakaryo/2.4G-battery-viewer.git`。

> 不要把 PAT 写进 remote URL 或提交到仓库；本方案只使用 HTTPS remote，让凭据管理器托管。

### 7.2 本地仓库状态（由本任务初始化）

- 本地已按「保留上游历史」重建：`main` = 上游 `f0e983e8` + 一个「Rust 重写」提交（fast-forward 可推），没有 `feat/rust-native` 分支；工作区干净。
- remote：`fork` → `https://github.com/bakaryo/2.4G-battery-viewer.git`（可写；**fork 仓库尚未创建**，本地 remote 已按该 URL 配好，创建后才能 push），`upstream` → `https://github.com/yszyszysz233/2.4G-battery-viewer.git`（只读 fetch，用于取上游基线/同步）。
- 本地已打 annotated tag `v2.1.0`（指向重写 commit）。
- 离线备份：`dist/wireless-battery-v2.1.0.bundle`（`git bundle create ... --branches --tags`，主分支是 `main`、含 tag；不推送）。

### 7.3 推送命令

~~~powershell
cd D:\Workbench\01-desktop-apps\wireless-battery

# 0) 首次：在 bakaryo 账号下创建 fork（需要用户授权 + gh 已登录 bakaryo）
gh repo fork yszyszysz233/2.4G-battery-viewer --clone=false

# 1) 检查 remote：fork（可写）+ upstream（只读）
git remote -v

# 2) 推 main：fast-forward（f0e983e8 -> 重写 commit），不需要 force
git push fork main

# 3) 推送本地已打好的 annotated tag（触发 CI：pack → 安装包 → 便携 zip → SHA256SUMS → Release）
git push fork v2.1.0

# 4) 查看 Actions 结果（需要 gh 已登录）
gh run list --repo bakaryo/2.4G-battery-viewer --limit 5
gh release view v2.1.0 --repo bakaryo/2.4G-battery-viewer
~~~

**如果需要给上游提 PR**（可选）：从 fork 网页发起 `bakaryo:main` → `yszyszysz233:main`（或临时新建分支）；本项目 README/NOTICE 已写明派生关系，PR 正文可用 `docs/PULL_REQUEST.md`（Electron 描述已修正）。

### 7.4 推送后验证

- `git ls-remote --heads fork` 的 `main` 指向重写 commit，父提交是 `f0e983e8`（GitHub 会显示 `1 commit ahead`，这是预期的）。
- GitHub 网页：`main` 即最新版；tag `v2.1.0` 在重写提交上；Actions 绿色。
- Release 页：`v2.1.0` 带 `WirelessBattery-2.1.0-win64-setup.exe`（主资产）、`WirelessBattery-2.1.0-win64.zip`、`SHA256SUMS`；下载后与本地哈希对比一致。
- 若 Actions 未触发：检查 Actions 是否启用、tag 是否推到了正确的提交。

### 7.5 凭据缺失时的备用交付

- 本地已生成 `dist/wireless-battery-v2.1.0.bundle`（含 `main` 与 tag `v2.1.0`），可拷到有凭据的机器上 `git clone wireless-battery-v2.1.0.bundle wireless-battery` 后按 §7.3 推送。
- 或者把 bundle + 仓库目录打包给用户，由用户在自己的 GitHub 账号下推送。

## 8. 待确认清单

| # | 事项 | 状态 / 建议 |
|---|---|---|
| 1 | 在 `bakaryo` 账号下创建 fork 并作为主仓库 | **已确认**（用户名已更正；fork 待用户授权后用 `gh repo fork` 创建） |
| 2 | 是否向上游开 issue 要 LICENSE | **已确认不做**：不加 LICENSE、不开 issue、不发邮件；只保留 NOTICE 说明 |
| 3 | Release 资产形态 | **已确认（用户追加）**：主资产 `WirelessBattery-2.1.0-win64-setup.exe`（NSIS per-user 安装包，无需管理员、默认 `D:\Programs\WirelessBattery`、可选开机自启、带卸载入口）+ 便携 zip + `SHA256SUMS` |
| 4 | 分支策略 | **已确认（用户追加）**：直接推 fork `main`，不建 `feat/rust-native`；重写 commit 叠在上游 `f0e983e8` 之上，普通 fast-forward push；参考 fork 上的旧设备分支与本仓库无关 |
| 5 | 默认分支 | **已确认**保持 `main`（默认分支即最新版） |
| 6 | `docs/NEW_REPO_PLAN.md` 是否随仓库公开 | 这是发布前的内部方案（含推送步骤与风险说明）；可保留（透明）或发布前移到私有/删除，二选一 |
| 7 | tag 版本号 | 建议 `v2.1.0`（与 Cargo.toml/exe 一致）；若想用 `v3.0.0` 表示架构重写，需要同步改 `Cargo.toml`、`pack.ps1` 的版本并重新构建（不在本任务范围） |

## 附录 A：本任务落地文件清单

| 文件 | 状态 | 说明 |
|---|---|---|
| `docs/NEW_REPO_PLAN.md` | 本文件 | 仓库定位、许可证、结构、CI、Release、推送步骤、待确认 |
| `NOTICE` | 新建 | 上游来源 + fork 关系 + 无 LICENSE 说明 + 改动说明（中英双语） |
| `pack.ps1` | 修改（lead） | 组装 `dist\WirelessBattery` 时复制 `NOTICE`，保证便携 zip 与安装目录内都有来源说明 |
| `README.md` | 由 lead 重写 | 按上游风格重写：设备警示 / 功能 / 安装（含 Releases 安装包）/ 使用 / 目录 / 实现细节 / 隐私 / 与上游差异 / 说明（许可证）/ 上游与致谢 |
| `.github/workflows/build.yml` | 由 lead 重写 | tag `v*` / 手动触发：Rust GNU + Python 3.13.9 + 便携 NSIS → release.ps1 → artifact + Release |
| `release.ps1` | 由 lead 重写 | pack → 便携 zip → NSIS 安装包 → SHA256SUMS（`dist\release\`） |
| `installer/wireless-battery.nsi`、`tools/build_installer.ps1` | lead 新建 | NSIS per-user 安装器 + `makensis` 构建脚本 |
| `.gitignore` | 修改 | 补全 `app/`、`build/`、`*.zip`、`*.bundle`、`*.pyo` 等 |
| `.git` / `dist/wireless-battery-v2.1.0.bundle` | 初始化 | 基于上游历史的重写提交、remote（fork/upstream）、tag `v2.1.0`、离线 bundle（不推送） |

## 附录 B：风险与回滚

| 风险 | 影响 | 应对 |
|---|---|---|
| 上游无 LICENSE，公开分发衍生代码有法律不确定性 | 可能被作者要求下架 | 已按用户决定只做 NOTICE 署名、不套许可证；收到异议立即下架 Release/转私有 |
| GitHub Actions 在 fork 上默认未启用 | tag 后没有自动 Release | 首次推送后到 Actions 页手动启用；或按 §6.2 手动发布 |
| CI 依赖 python.org 下载 embeddable | 下载失败导致构建失败 | 版本固定 3.13.9；失败时重跑；可后续加 actions/cache 缓存 |
| Windows runner 分钟数消耗 | 每次构建约 5–8 分钟 | 只在 tag 与手动触发时构建，避免无关提交 |
| 安装包未做代码签名 | SmartScreen 可能提示「未知发布者」，用户安装时犹豫 | Release/README 注明来源与 SHA256 校验；后续可考虑代码签名证书 |
| 把 `runtime/` / `dist/` 误提交 | 仓库膨胀 20 MB+ | `.gitignore` 已覆盖；提交前用 `git status` / `git ls-files` 复核 |
| 误碰参考 fork 的分支 | 影响他人仓库 | 推送只涉及本仓库 `main` 与 tag `v2.1.0`；不向其它仓库推送 |
| 推送后想撤销 | 已公开的 tag/Release | 删 Release + 删 tag（`gh release delete` / `git push --delete`）；已公开分支用 revert 而非 force push |

## 附录 C：与已有分支 / PR 文档的关系

- `feat/selectable-devices-gpw2-s99-x9`：上一轮「可选择设备 + GPW2/S99/X9」适配尝试（在参考 fork 上，仅作 PR 风格参考）；它不在本仓库新建的 fork 里，本方案不涉及。发行版从 `main` 出。
- `docs/PULL_REQUEST.md`：给上游提 PR 的正文草稿，内容以本仓库为主；「上游是 Electron」的错误描述已修正为「项目上一版是 Electron」。