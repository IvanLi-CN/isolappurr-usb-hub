# 规格（Spec）总览

本目录用于管理工作项的规格与追踪：记录范围、验收标准、任务清单与状态，作为交付依据；实现与验证应以对应 `SPEC.md` 为准。

> Legacy compatibility: historical repos may still contain `docs/plan/**/PLAN.md`. New entries live under `docs/specs/**/SPEC.md`.

## 新工作项入口

- 新开主题统一落在 `docs/specs/<topic>/SPEC.md`，其中 `<topic>` 为稳定 kebab-case slug。
- 已迁移到 `docs/specs/**` 的工作项，后续维护继续在对应 `SPEC.md` 中完成。
- 仍需引用 legacy 内容时，应在新 spec 中显式标注“承接自哪个 `docs/plan/**`”，避免双来源口径。
- 尚未迁移的既有计划可以暂时继续保留在 `docs/plan/**`，直到单独完成迁移。

## 目录与命名规则

- 每个新 spec 使用目录 `docs/specs/<topic>/SPEC.md`。
- 既有带 ID 的目录是兼容性输入，保留其原始路径与索引规则。
- 对既有 `<id>-<title>` 目录，`<id>` 使用 5 字符 nanoId 风格的小写标识。
  - 推荐字符集（小写 + 避免易混淆字符）：`23456789abcdefghjkmnpqrstuvwxyz`
  - 正则：`[23456789abcdefghjkmnpqrstuvwxyz]{5}`
- 对既有目录，`<title>` 使用稳定的 kebab-case slug；若标题文案变化，优先改 `Title`，不强制改目录名。

## 状态（Status）说明

仅允许使用以下状态值：

- `待设计`：范围/约束/验收标准尚未冻结，仍在补齐信息与决策。
- `待实现`：规格已冻结，允许进入实现阶段。
- `跳过`：规格已冻结或部分完成，但当前明确不应自动开工。
- `部分完成（x/y）`：实现进行中；`y` 为该 spec 的里程碑数，`x` 为已完成里程碑数。
- `已完成`：规格对应的交付已经完成。
- `作废`：不再推进。
- `重新设计（#<id>）`：该规格被另一个规格取代；`#<id>` 指向新的规格编号。

## `Last` 字段约定（推进时间）

- `Last` 表示该规格上一次发生“推进进度/口径变化”的日期。
- 仅在以下情况更新 `Last`：
  - `Status` 变化
  - 里程碑勾选变化
  - 范围、验收标准或关联约束发生实质变化

## `SPEC.md` 最小结构

每个 `SPEC.md` 至少应包含：

- 背景 / 问题陈述
- 目标 / 非目标
- 范围（in/out）
- 需求列表（MUST/SHOULD/COULD）
- 验收标准（Given/When/Then + 边界/异常）
- 里程碑（Milestones）
- 风险与开放问题

## Current Topic Specs

| Topic | Lifecycle | Implementation | Spec | Successor | Notes |
|-------|-----------|----------------|------|-----------|-------|
| Brand marketing asset themes | active | implemented | `brand-marketing-asset-themes/SPEC.md` | - | Reproducible light and dark poster/social marketing exports |
| Device display name | active | implemented | `device-display-name/SPEC.md` | - | Hardware-owned UTF-8 label with stable device identity and cross-transport client fallback |
| Worktree bootstrap | active | implemented | `worktree-bootstrap/SPEC.md` | - | Lefthook linked-worktree dependency recovery with required smoke coverage |
| tps-husb dual-PD hardware | active | netlist and Gerber archived; input PD fixed/PPS verified; output Fixed Source 3 A / 60 W profile cap with budget-limited no-load contracts validated, PPS/5 A/100 W and loaded validation pending | `tps-husb-dual-pd-hardware/SPEC.md` | - | Independent variant; HUSB311BLA input, FUSB302B output, NMOS input paths |
| USB-C input PD manual request | active | implemented; HIL pending | `hk3mv-usb-c-input-pd-request/SPEC.md` | - | Host-specified fixed/PPS input contract for `tps-husb` bring-up verification |

## Legacy Index

| ID   | Title | Status | Spec | Last | Notes |
|-----:|-------|--------|------|------|-------|
| j9twf | GC9307 正常界面（USB-A + USB-C/PD 双口电参量） | 已完成 | `j9twf-gc9307-normal-ui/SPEC.md` | 2026-06-16 | White-background palette sync plus shared U17 5 A calibration constants and applied-setpoint wording alignment |
| 3xckq | INA226 兼容地址 fallback | 已完成 | `3xckq-ina226-fallback-addresses/SPEC.md` | 2026-03-11 | Depends on `j9twf`; probe-stage Address/Data NAK fallback only |
| 3j4df | GC9307 外壳联动 Dashboard UI | 已完成 | `3j4df-gc9307-shell-dashboard-ui/SPEC.md` | 2026-04-13 | Hardware-validated shell palette, larger header chips, and fixed rounded-chip renderer on GC9307 |
| 8885f | GC9307 无闪屏 async 渲染与 PSRAM 双缓冲 | 已完成 | `8885f-gc9307-async-psram-render/SPEC.md` | 2026-04-14 | Async SPI/I2C + PSRAM front/back framebuffer + dirty-band flush |
| jqapx | SW2303 高压 PPS PDO 缺失定位与修复 | 已完成 | `jqapx-sw2303-pps-high-voltage-pdo/SPEC.md` | 2026-04-15 | Structured PD/PPS capability readback, auto-mode PPS fix, and hardware validation completed |
| dzcaw | USB-C TPS Power Config | 已完成 | `dzcaw-usb-c-tps-power-config/SPEC.md` | 2026-06-17 | SW2303-only persisted power config plus runtime `Power`/TPS `DISCHG` controls, manual high-voltage heating warning, and TPS `IOUT_LIMIT` diagnostics/readback semantics |
| 6xrna | 隔离侧 USB 状态指示 | 已完成 | `6xrna-ch318-ledd-upstream-link/SPEC.md` | 2026-05-16 | GPIO18/UP0_PG active-high fault sampling and GPIO6/LEDD active-low ready sampling; hub API exposes isolated status fields |
| u5b2c | USB 通信、固件更新与 Wi-Fi provisioning | 已验证 | `u5b2c-usb-console-provisioning/SPEC.md` | 2026-07-18 | Web Serial, Local USB, EEPROM Wi-Fi config, firmware update, saved-device shell header/drawer contract, and equal-grade communication path matrix |
| tvhca | USB-C 下行通道路由切换 | 已完成 | `tvhca-usb-c-downstream-route/SPEC.md` | 2026-05-18 | MCU / USB-C route switching, EEPROM persistence, versioned port capability declarations, firmware source metadata, HTTP/USB JSONL API, Web UI, and dual-button shortcut |
| r7m2q | CLI/devd host-tools alignment | 已验证 | `r7m2q-cli-devd-alignment/SPEC.md` | 2026-06-16 | Split `isolapurr-devd` + `isolapurr`, repo-managed workflow truth-source cleanup, maintainer doc routing, and released CLI command contract gates |
| x6cua | Device identify and locate | 已验证 | `x6cua-device-identify/SPEC.md` | 2026-08-03 | Fixed five-second device identity display, buzzer, explicit capability negotiation, and Web Locate controls |
| jdyh2 | PR label driven automatic release | 已被取代 | `jdyh2-pr-label-release-automation/SPEC.md` | 2026-12-13 | 旧选择：Label Gate 驱动版本分配。现由 `docs/adr/0005-manual-release-intent.md` 与 `.github/release-contract.json` 取代，PR labels 不再决定版本 |
| d8s4n | Source structure guard | 已完成 | `d8s4n-source-structure-guard/SPEC.md` | 2026-06-02 | Source length guard, generated-file exemption, and oversized source split |
| k7p9x | Firmware Validation Contract | 已完成 | `k7p9x-firmware-validation-contract/SPEC.md` | 2026-06-13 | Shared no_std firmware core host tests plus firmware-check validation entrypoint |
| kvbq9 | Web demo surface policy | 已完成 | `kvbq9-web-demo-surface-policy/SPEC.md` | 2026-06-18 | Formal Web verification surfaces locked to production pages, controlled SPA `?demo=true|false`, composite Storybook stories, and spec-owned visual evidence; extra demo pages and page-level stories forbidden |
| kk6gk | Web error states | 已完成 | `kk6gk-web-error-states/SPEC.md` | 2026-06-18 | Standalone page-level 404, missing saved-device error state, and spec-owned full-viewport browser evidence |
| tfzd3 | PWA 启动壳与启动恢复 | 已完成 | `tfzd3-pwa-launch-recovery/SPEC.md` | 2026-07-22 | Installed-PWA startup shell, failure recovery shell, proactive prompt-preserving update discovery, GitHub Pages hashed-asset retention window, and `/flash` PWA workbench metadata caching plus in-session refresh |
| m7q4v | tps-fusb 双 FUSB302B PD 与电源路径硬件 | 待实现 | `m7q4v-tps-fusb-dual-pd-hardware/SPEC.md` | 2026-08-29 | Next hardware variant; archived independent netlist baseline, with PCB, production data, and firmware still pending |
| — | tps-fusb firmware 与硬件发现 | 部分完成：admission / discovery / safe mismatch / build 门禁 / catalog 校验 / host 烧录校验已落地；FUSB Source HIL 与发布门禁待完成 | `tps-fusb-firmware-hardware-discovery/SPEC.md` | 2026-08-29 | Shared admission, topology-only compatibility, safe mismatch mode, and multi-surface flash pre/postflight are implemented; FUSB Source HIL and release gates remain |
