# IsolaPurr USB Hub

IsolaPurr USB Hub 是一个带 USB‑C 上行口、一个 USB‑C 下行口和一个 USB‑A 下行口的有源 USB 集线器/供电模块，重点特性是：

- 上行：USB‑C 口（数据 + 供电），使用 **CH334P** 做 USB2.0 Hub 控制。  
- 下行 USB‑A ×1：使用 **URB2405S‑3WR3** 隔离 DC/DC 模块独立供电，实现数据与电源隔离。  
- USB‑C 供电与可调输出按硬件 variant 实现：当前 `tps-sw` 使用
  **CH224Q + TPS55288 + SW2303**；设计中的 `tps-fusb` 使用两颗
  **FUSB302B + TPS55288**，由 MCU 固件分别实现 USB‑PD sink/source 的
  PD 3.0 Fixed + PPS。独立迭代的 `tps-husb` 使用 HUSB311BLA 输入 TCPC、
  FUSB302B 输出 PHY 和 LM74800-Q1 外部 NMOS 输入路径。variant 状态与适用文档见
  [`docs/hardware-variants.md`](docs/hardware-variants.md)。
- 各版 MCU 使用规范分别见 [`tps-sw`](docs/mcu-resource-allocation-tps-sw.md)、
  [`tps-fusb`](docs/mcu-resource-allocation-tps-fusb.md) 和
  [`tps-husb`](docs/mcu-resource-allocation-tps-husb.md)，不得跨 variant 混用。
- 电源输入按 variant 区分：当前 `tps-sw` 使用 USB‑PD 输入与 DC5025 的
  既有 OR-ing 路径；设计中的 `tps-fusb` 将由 MCU 在两路 PMOS 输入之间
  执行 DC 优先的 PMOS 主动增强互斥控制，避免两路输入同时被 gate driver
  主动导通；单 PMOS 体二极管冷启动路径仍然存在。模块规范见
  [`docs/tps-fusb-input-power-path-selection.md`](docs/tps-fusb-input-power-path-selection.md)。
  `tps-husb` 的 DC 双 NMOS 路与 USB 单 NMOS 理想二极管路另见
  [`docs/tps-husb-input-power-path-selection.md`](docs/tps-husb-input-power-path-selection.md)。

本仓库将包含完整的原理图、PCB、固件以及相关文档与数据手册的 Markdown 版本。

## 目录结构

当前主要目录：

- `src/` / `Cargo.toml`  
  - ESP32‑S3 固件（Rust `no_std`），用于对电源/协议芯片进行动态控制与状态读取（后续会逐步补齐功能）。  
- `crates/isolapurr-firmware-core/`
  - 固件共享 `no_std` core crate，承载可在 host 上测试的纯逻辑，例如电源配置、显示策略、idle-bias 计算、遥测推导与 EEPROM 记录编码。
- `crates/fusb302/`
  - 本地 vendored `fusb302` PHY 驱动，通过 `[patch.crates-io]` 覆盖上游 0.2.2，提供 Source 所需的 `HostCurrent`、`TOG_RD_ONLY` 等控制。
- `web/`  
  - React SPA Web 界面（Vite + React + TypeScript），支持 GitHub Pages 部署。  
- `tools/isolapurr-host/`
  - Released-style host tools：`isolapurr-devd` 本地 daemon 与 `isolapurr` 用户 CLI。
- `skills/`
  - `vercel-labs/skills` 兼容的 Agent skills：`isolapurr-user-operations` 用于 released host tools 用户操作，`isolapurr-developer-operations` 用于源码开发/维护操作，`isolapurr-maintainer-workflow` 是本仓内部维护入口。
- `hardware/`
  - 硬件方案产物：当前 `tps-sw` 网表位于 `hardware/tps-sw/netlist.enet`；
    `tps-fusb` 与 `tps-husb` 的独立设计基线分别位于
    `hardware/tps-fusb/netlist.enet` 和 `hardware/tps-husb/netlist.enet`。
    `tps-husb` 网表与 Gerber 制造文件保存在
    [`hardware/tps-husb/manufacturing/2026-09-30/`](hardware/tps-husb/manufacturing/2026-09-30/MANIFEST.md)。
    `tps-fusb` 仍是设计基线，不代表
    PCB、BOM、生产贴装或固件支持已经完成。
- `docs/datasheets/`  
  - `ch224q-datasheet.md` – CH224Q/CH224A/CH224K/CH224D/CH221K 的官方手册 Markdown 版。  
  - `ch217-datasheet.md` – CH217 USB 限流配电开关芯片手册 Markdown 版。  
  - `urb2405s-3wr3-datasheet.md` – URB/URA‑3WR3 3 W 隔离 DC/DC 模块手册 Markdown 版（基于 Hi‑Link HLK‑URB_S‑3WR3）。  
  - `urb2405s-6wr3-datasheet.md` – URB/URA‑6WR3 6 W 隔离 DC/DC 模块手册摘要（基于 MORNSUN URB_S‑6WR3 系列）。  
  - `tps55288-datasheet.md` – TI TPS55288 Buck‑Boost 转换器手册 Markdown 版。  
  - `tps62933-datasheet.md` – TI TPS6293x / TPS62933 降压转换器手册 Markdown 版。  
  - `tvs0500-datasheet.md` – TI TVS0500 5 V Flat‑Clamp 浪涌保护器件手册 Markdown 版（TVS0500DRVR 用于 VBUS 保护）。  
  - `images/` – 上述数据手册中引用的本地图片资源。

其他设计笔记：

- `docs/ch217-upstream-vbus-protection.md` – 上行 USB‑C VBUS 使用 CH217 替代 PPTC 的设计记录。  
- `docs/tps62933-uvlo-en-divider.md` – `tps-sw` 的 TPS62933 通过 EN 分压实现约 8 V UVLO（`330 kΩ / 56 kΩ`）的选型记录。
- `docs/tps55288-uvlo-en-divider.md` – TPS55288 通过 EN/UVLO 分压实现约 8 V LVLO（`200 kΩ / 36 kΩ`）的选型记录。  

后续会补充：

- `hardware/` – 原理图与 PCB 源文件（KiCad / Altium 等，视实际选型而定）。  
- `firmware/` – 如未来出现多固件/多 MCU，可将根目录固件迁移到该目录下分目标管理。  
- `mechanical/` – 外壳及 3D 模型（若有）。

## 开发与文档约定

- 项目中 **不保存 PDF 数据手册**，统一转为 Markdown + 本地图片，放在 `docs/datasheets/`。  
- 如需新增器件，请优先将数据手册转换为 Markdown，并在 README 中补充说明。  
- 维护流程真相源见 [`docs/maintainer-workflow.md`](docs/maintainer-workflow.md)；其中说明了什么时候走 user skill、developer skill、repo-private maintainer workflow、spec sync 和 project-doc sync。
- 提交信息遵循 Conventional Commits（英文）规范，例如：  
  - `docs: add markdown datasheets`  
  - `feat: add upstream power mux schematic`

## 状态

目前仓库包含 ESP32-S3 固件、Web 控制台、Tauri desktop shell，以及 released-style host tools。三种正式通信方案是 `Wi-Fi / LAN`、`Web Serial` 和 `Local USB`；它们是等价交付路径，只是能力边界不同，不是质量等级不同。默认偏好只在多路同时立即可用时才存在，且只表示同一设备的主路选择，不表示方案优先级高低。Local USB 的长期用户边界是 `isolapurr-devd` + `isolapurr`；CLI 通过本机 IPC 连接 devd，不通过 localhost HTTP。Web Serial 仍是正式浏览器路径。

### 通信方案总览

项目保留多种通信方案，是因为同一台 Hub 会出现在不同生命周期和使用环境里：首次联网前需要 USB provisioning，日常桌面控制可能直接走 LAN，浏览器使用者可能只授权 Web Serial，桌面工具则需要本机 daemon 承担烧录、串口独占和身份校验。这些是场景差异，不是产品等级差异。

- `Wi-Fi / LAN`：适合设备已联网、浏览器或桌面端可直连局域网地址的场景。它是正式产品通道，不是“低配兜底”，但会受浏览器私网访问策略和设备是否已成功绑定 LAN 地址影响。
- `Web Serial`：适合浏览器已授权 USB、并且用户希望在页面内直接和硬件交互的场景。它提供正式的 USB 连接体验，尤其适合无需依赖本机 daemon 的浏览器使用方式。
- `Local USB`：适合桌面 App 或 released host-tools 场景。它提供本机串口、代理、烧录和监视能力，适合需要稳定硬件操作、身份校验和本地工具链支持的工作流。

共通规则：

- 除了各自明确写出的功能限制外，三条方案在交付品质上平等。
- 只有当多个方案都已经“立即可用”时，运行时才做默认偏好选择。
- 默认偏好采用“记住上次成功方案”的稳定策略；当该方案不可用时，再切换到其他立即可用方案。
- 如果某个功能要求特定通道，那是能力边界，不是方案等级差异。

## 开发快速开始

如果你安装了 `just`，建议按以下顺序：

- 构建/测试 host tools：`just host-tools-build` / `just host-tools-test`
- 从源码启动 IPC devd：`just devd-serve`（默认无客户端空闲一段时间后退出；开发时可用 `--idle-timeout-secs 0` 保持常驻）
- 从源码运行 CLI：`just isolapurr devices`（会优先连接默认 IPC endpoint，找不到 daemon 时尝试自动启动同构建目录下的 `isolapurr-devd`，daemon 空闲后自退）
- 仅在需要给浏览器/调试 UI 暴露 localhost API 时启动 HTTP bridge：`just devd-http-bridge --bind 127.0.0.1:51200 --allow-dev-cors`
- 刷新 Web/PWA + Desktop 安装图标：`just desktop-icons`
- 普通 Local USB 操作会先校验设备正在运行 IsolaPurr 项目固件且版本兼容；下载模式、非项目固件或旧版本会被拒绝，并提示首次烧录或升级固件。
- 首次使用或清理过构建产物后，先构建本机 CLI：`just desktop-agent-build`
- 列出 Local USB 候选串口：`just ports`
- 选择 Local USB 端口：`just select-port`（若设备已运行项目固件，会写入端口与 `device_id`/`mac`；若是全新硬件或下载模式，会写入 owner-confirmed 端口用于首次烧录）
- 生成 app `.bin`：`just firmware-bin`
- 烧录：`just flash`（首次烧录会要求再次输入 `yes`，写入 bootloader/partition/app 后尝试回填设备身份；后续已确认烧录只写 app）
- 身份确认后烧录 + reset + 监视：`just flash-monitor`

启用本地 Git hooks（格式化 + commitlint）：

- 安装提交工具依赖：`bun install`
- 安装 hooks：`just hooks-install`（等价于 `lefthook install`）
- 新 linked worktree 会通过共享 Lefthook `post-checkout` hook best-effort 恢复 root/Web Bun 与 firmware、host-tools、desktop Cargo 依赖；严格修复使用 `just worktree-bootstrap`。
- Worktree bootstrap 只使用 lockfile，不安装 toolchain 或 Playwright browser，也不会复制/覆盖 `.env`、`.esp32-port`、端口缓存或硬件状态；自动路径失败只告警，手动入口返回聚合失败码。

### Agent skills

本仓的 Agent skills 放在 `skills/`，按 `vercel-labs/skills` 约定安装；不要手动复制或链接到 `~/.codex/skills`。

仓内 skill 文件入口：

- [`skills/isolapurr-user-operations/SKILL.md`](skills/isolapurr-user-operations/SKILL.md)
- [`skills/isolapurr-developer-operations/SKILL.md`](skills/isolapurr-developer-operations/SKILL.md)
- [`skills/isolapurr-maintainer-workflow/SKILL.md`](skills/isolapurr-maintainer-workflow/SKILL.md)

普通用户不需要克隆本仓，只安装用户操作 skill：

- `npx --yes skills add https://github.com/IvanLi-CN/isolappurr-usb-hub --skill isolapurr-user-operations -y`
- 上面的 GitHub URL 使用当前远端仓库名；产品、固件与本地目录名仍使用 `isolapurr-usb-hub`。
- 内容边界：使用 release 版 `isolapurr` / `isolapurr-devd` 与正式 Web Serial 路径；缺少 host tools 时，skill 会先展示安装计划并在确认后运行 release installer；安装与 `--help` 验证完成前，不列出硬件、不扫描系统 USB/串口、不要求源码 checkout、Rust、Bun、Just 或本地构建缓存。
- 当前 released surface 以 `status --device-id|--url`、`hardware save --device-id ...`、`power ...`、`diagnostics export`、`settings reset wifi|other` 为准；README 和 repo skill 不再把旧的 status/hardware-save selector 变体当成正式入口。
- 如确实需要用户级全局安装，再显式加 `--global`。

普通用户直接安装 host tools 时，也可使用 release installer：

- macOS/Linux：`curl -fsSLO https://github.com/IvanLi-CN/isolappurr-usb-hub/releases/latest/download/install-isolapurr-host.sh && bash install-isolapurr-host.sh`
- Windows：下载 `https://github.com/IvanLi-CN/isolappurr-usb-hub/releases/latest/download/install-isolapurr-host.ps1` 后运行 `powershell -ExecutionPolicy Bypass -File .\install-isolapurr-host.ps1`
- installer 会下载匹配平台的 `isolapurr-host-tools-<platform>.tar.gz`，用同一 release 的 `SHA256SUMS` 校验，并安装 `isolapurr` / `isolapurr-devd` 到用户目录；不会自动修改 shell profile 或系统 PATH。若 release 或 installer asset 尚不可用，应报告该 blocker 并停止，而不是改用系统串口枚举或源码路径代替。

项目开发者或维护者已经有源码 checkout 时，再使用本地路径查看/安装开发 skill：

- 查看本仓可安装的 skills：`npx --yes skills add . --list`
- 安装开发/维护 skill：`npx --yes skills add . --skill isolapurr-developer-operations -y`
- 内容边界：使用 Just、源码构建、release assets、HIL/debug、Web/Desktop/Firmware 验证与维护流程。
- 仓库内部维护路由见 [`docs/maintainer-workflow.md`](docs/maintainer-workflow.md)；`isolapurr-maintainer-workflow` 是 repo-private 入口，不作为普通用户安装目标宣传。

### 固件（ESP32‑S3 / Rust no_std / defmt）

- 构建：`just build`（默认 `board_tps_sw`；FUSB 版本使用 `FIRMWARE_PROFILE=board_tps_fusb just build`，`tps-husb` 使用 `FIRMWARE_PROFILE=board_tps_husb just build`）。三个 profile
  （`board_tps_sw`、`board_tps_fusb`、`board_tps_husb`）必须显式选择，
  不能使用不带 profile 的裸 `cargo build`。
- 固件本地验证：`just firmware-check`
  - 该命令会运行 ESP 固件 build、共享 firmware core host tests、FUSB302 driver host tests（默认与 async），以及 host tools tests。
  - 根目录 `cargo test` 不是当前仓库的固件测试入口；默认目标是 `xtensa-esp32s3-none-elf`，该目标不提供 Rust 标准 test harness。
- 只跑共享纯逻辑测试：`just firmware-core-test`
- 只跑 FUSB302 驱动测试：`just fusb302-test`
- Local USB 烧录 + 串口监视（推荐）：`just flash-monitor`
  - 由项目内 `isolapurr-desktop` CLI 执行；`.esp32-port` 是 owner-confirmed 端口与身份偏好缓存。
  - 常规烧录前会通过 JSONL `info` 校验 `device_id` / `mac`，只写 app `.bin` 到 `0x10000`；全新硬件或下载模式可先 `just select-port` 再 `just flash` 做一次未识别 bootstrap 烧录，用 ELF 写入 bootloader、partition table 和 app。
- `cargo run --release`（可选）：会通过 `tools/mcu-agentd-runner` 调用项目内 Local USB runner（同样要求先运行 `PORT=/dev/cu.xxx just identify`，不会自动选串口）。
- `mcu-agentd` 仅作为 legacy/emergency 工具保留；默认开发流程不得依赖它。

#### 网络功能（Wi‑Fi + mDNS + HTTP）

Plan `#0003` 引入了默认启用的网络与 USB JSONL 能力（feature：`net_http`）：

- Wi‑Fi STA 联网（默认 DHCP；可选静态 IPv4）
- mDNS：`<hostname>.local` 解析 + `_http._tcp.local` 服务发现
- HTTP：`GET /` 返回 `Hello World`
- HTTP APIs：`/api/v1/...`（JSON，供 Web UI 调用：端口遥测、Power、Data link 与兼容 Replug 脉冲、USB-C/TPS power config、EEPROM 设备显示名称、settings reset）
- Web 对接：支持 CORS + Chrome/Chromium 的 Private Network Access（PNA）预检（用于 HTTPS Pages → HTTP 设备）
- UI 兜底：左右键同时按住 1–5 秒后松手，显示 ID / IPv4（>5 秒作废；未联网显示 `NO WIFI`/`NO IP`）

启用方式与排障命令见：`docs/networking.md`。

### Web（React SPA / bun）

- 安装依赖：`cd web && bun install`
- 本地开发：`cd web && bun dev`
- 默认端口（高位，避免冲突）：Web `http://127.0.0.1:45173`；Storybook `http://127.0.0.1:46006`；Preview `http://127.0.0.1:45175`
- 发现/添加设备：
  - 推荐：使用 Desktop App（Plan `#0008`）做 mDNS/DNS‑SD 自动发现；
  - GitHub Pages / 浏览器：无法使用 mDNS；请使用 “+ Add → IP scan (advanced)” 手动输入 CIDR 扫描，或直接手动填写 Base URL 添加。
- 设备页：Overview / Settings / Power；Settings 页用于 Wi-Fi、USB-C mode、firmware update 和分范围 settings reset，Power 页用于 SW2303 USB-C capability、manual TPS 输出和 host-lock 保护的高级设置。
- 在线且支持 `identify` capability 的设备可从侧栏 Locate 图标或 Firmware flash 的 Target 区触发 5 秒定位提示；released CLI 也支持 `isolapurr identify --device-id <device-id>` 或 `--url <base-url>`。
- released CLI 的 `isolapurr power` 面向保存态 power config：`power show` 汇总保存配置与实时 USB-C 状态，`power config show|set` 管理完整 saved power config，`power output ...` 与 `power source-capability set` 继续作为兼容入口复用同一配置写回路径。
- 质量门槛：`cd web && bun run check`
- 构建：`cd web && bun run build`
- Unit tests：`cd web && bun run test:unit`
- Storybook：`cd web && bun run storybook`
- Storybook（CI）：`cd web && bun run build-storybook && bun run test:storybook`
- E2E（Playwright）：`cd web && bun run build && bun run test:e2e`
- Web verification surfaces follow
  [`docs/specs/kvbq9-web-demo-surface-policy/SPEC.md`](docs/specs/kvbq9-web-demo-surface-policy/SPEC.md):
  production route proof stays on the real SPA pages, the formal owner-facing
  demo entrypoint is `?demo=true|false` on those same SPA routes, Storybook is
  reserved for reusable components and composite surfaces, and `/demo/*` pages
  plus page-level Storybook stories are not part of the allowed workflow.

### Desktop（Tauri / macOS 首发）

Plan `#0008` 引入 Desktop App；CLI/devd alignment 后，桌面壳定位为 GUI 客户端，Local USB 的 released-style 主路径是 `isolapurr-devd` + `isolapurr`。

- 构建（生成 `.app`）：`cd desktop && cargo tauri build --ci --bundles app --no-sign`
- macOS 首次运行放行（Gatekeeper）：见 `docs/desktop/macos-first-run.md`
- 详细开发/CLI 用法：见 `desktop/README.md`

### GitHub Pages

- 发布是手动操作：`.github/workflows/release.yml` 只由 `workflow_dispatch` 触发，唯一的 `target` 输入接受 `patch`、`minor`、`major`，或完整版本（例如 `0.13.0`、`0.13.0-dev.1`）。版本由执行端按最近一个正式 release 解析，不从 PR label、文件名或合并顺序推断。
- 发布 source 固定为触发时所在的 `main` 提交；触发后 `main` 再前进不影响本次发布。正式版本会创建 draft release、单次构建 public `web/dist`、用同一构建上传 release web asset 并部署 Pages，确认 Pages 成功后才发布 release。
- 带 prerelease 标识的版本只发布 prerelease 与资产，不更新 latest，也不更新默认 GitHub Pages 公开面。
- `.github/workflows/pages.yml` 现在只承担 `Pages / PR build` 检查，以及 `workflow_dispatch(release_tag=...)` 的 stable backfill；它不会在普通 `push main` 时直接重建并覆盖默认公开站点。
- 说明：为了支持 SPA 路由的“刷新/直达”，构建产物会额外生成 `web/dist/404.html`。

## 许可证

除 `docs/datasheets/` 等第三方资料外，本仓库的原创代码与文档以 `MIT OR Apache-2.0` 双许可证发布（见 `LICENSE-MIT` / `LICENSE-APACHE`）。
