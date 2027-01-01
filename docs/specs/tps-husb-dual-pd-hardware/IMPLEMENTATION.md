# `tps-husb` 双 PD 电源路径硬件实现状态

> 规范以 `./SPEC.md` 为准；本文记录当前可验证的落地范围。

## Current Status

- Implementation: 网表与 Gerber 制造文件已保存在本版目录；`tps-husb` Fixed Source runtime 已接入 I2C1 上的 U11 FUSB302、I2C0 上的 TPS55288/GPIO36/37，并完成 Source toggle、CC 方向识别、VBUS 安全检查、SOP' 线缆发现、Source_Capabilities 广播、Accept/PS_RDY 和 TPS55288 电压转换。Fixed Source 转换已实现 `tSrcTransition` 等待、TPS55288 2.5 mV/µs 斜率、严格 VBUS 窗口与 `tSrcSettle`/`tSrcReady`/`tSrcTransReq` 截止时间检查，并使用 FPWM 保持空载静态电压在 `vSrcNew` 内。LoadLynx 可完成 5/9/12/15/20 V Fixed PDO 识别与空载合同建立；6 A 线缆被识别为 5 A 后 PDO 上限为 5 A。当前阶段只做协议与空载 sink 电压验证，不做带载测试；PPS、输入功率预算门控、板级热/电气资格和 20 V / 5 A 满载 100 W 仍属于后续能力交付。
- Lifecycle: active
- Catalog note: 独立新增版本，不替代 `tps-fusb` 或 `tps-sw`。

## Implementation Coverage

- `REQ-HUSB-001`: `hardware/tps-husb/netlist.enet` 与本版文档和目录索引；源文件 SHA-256 为 `4dbb26d6a1d2dcb6d5ce968be72b4398958bac0b4d9f2919fa8c7dfe0e94ff2a`。
- `REQ-HUSB-002`: 本版网表与 `docs/tps-husb-hardware-design.md` 描述 U10/U11/U14 分工及保留的 R28/R30。
- `REQ-HUSB-003`: `docs/tps-husb-input-power-path-selection.md` 记录 DC/USB 拓扑和 `DC_CE` 极性。
- `REQ-HUSB-004`: `docs/mcu-resource-allocation-tps-husb.md` 与 `docs/netlist/tps-husb-checklist.md` 记录 RN4 默认态和 GPIO/I2C 归属。
- `REQ-HUSB-005`: `hardware/tps-husb/manufacturing/2026-09-30/` 保存网表与 Gerber ZIP 原始字节；`MANIFEST.md` 记录 SHA-256、来源关系和导出物边界。
- `REQ-HUSB-006`: 规格已冻结为输出 Fixed PDO 5/9/12/15/20 V；`pd_source` 核心策略和 `tps-husb` Source runtime 已形成代码闭环，并通过 LoadLynx 的 3 A 与 5 A Fixed PDO 合同验证；未发现 5 A 线缆时回退 3 A，输入预算与板级资格门控仍未实现。
- `REQ-HUSB-007`: 最终目标已冻结为 Fixed + PPS Source；5 A 线缆身份发现已实现（SOP' Discover Identity + VCONN + Cable VDO 5 A 判定），PPS、输入预算门控、板级资格、20 V / 5 A 满载 100 W 与协议分析仪验证仍未完成。

## Output Stage Preconditions

输出口要出电，必须先满足下面这条链路；任何一环不成立，TPS55288 都会在 I2C0 上表现为 NACK，而同一总线上的 U17/U10 仍正常应答，容易被误判为固件缺陷。

- **GPIO 归属与极性**（据 `hardware/tps-husb/netlist.enet` 与 BSS138PS 手册 Table 2：1=S1、2=G1、3=D2、4=S2、5=G2、6=D1）：GPIO36 `TPS_USB_C_VBUS_EN` 拉低 Q7 第二管，使 `VBUS_GATE` 为低、Q6 导通，输出 VBUS 接通；GPIO37 `CE_TPS` 拉低 Q7 第一管，使 `TPS_EN` 回到 R28/R30 分压值，放开对 TPS55288 的使能下拉。RN4 默认态（GPIO36 低、GPIO37 高）因此是「变换器使能、VBUS 门断开」。
- **TPS55288 的 VCC 来源**：U14 第 15 脚（MODE）经 R35 = 75.0 kΩ 接地，对应手册 Table 7-2 的 External VCC / `74h` / PFM 档，即 VCC 取板上 `+5V`，不是芯片内部 LDO。
- **`+5V` 的建立条件**：`+5V` 由 U6（TPS62933，L4）从 VSYS 产生，EN 分压 R16/R17 = 330 kΩ/56 kΩ，VSYS 约需 8.5 V 以上；TPS55288 自身 EN 分压 R28/R30 = 200 kΩ/36 kΩ，约需 VSYS 8.1 V 以上。输入 PD 合同低于该门限时，输出口既无 VCC 也无使能。

## Bring-up Evidence

以下读数是在更换 5 V DCDC 控制器之前取得；不能代表更换后的状态：

- **I2C0 应答地址**：`0x41`（U17）、`0x48`（U23）、`0x4e`（U10）、`0x50`（U21）；
  `0x74` 与 `0x75` 均无应答，即 U14 TPS55288 不在总线上。
- **I2C1 应答地址**：`0x22`（U11）、`0x40`（U13）。U13 身份寄存器 `0xFE`
  返回 `0x5449`，说明测量通路本身正常，其读数为真实值。
- **更换前 `+5V` 实测为 0 mV**：把 GPIO16 `P1_EN#` 拉低（U12 CH217K 低有效使能）后
  U13 读 `P1_VBUS` 仍为 0。该读数以 U12 确实被使能为前提，因此只是与 U14 沉默
  一致的旁证；决定性证据仍是 U14 在 `0x74`/`0x75` 上均无应答。
- **`VOUT_TPS` 实测为 0**：U17 读数与变换器未工作一致。
- **GPIO 极性不是原因**：`VBUS_GATE`/`CE_TPS` 四种电平组合下 U14 全部 NACK。

更换前的排查顺序是 VSYS → U6 使能分压 → L4/`+5V`，而不是 PD 固件。

## Fixed Source 互操作验证

- **CC 方向识别**：FUSB302 Source toggle 阶段使用默认 80 µA Rp；附着后先按 BC_LVL 确认 CC 上是 Rd（5.1 kΩ）而不是 e-marker 线缆的 Ra（1 kΩ），再切换到 3 A Rp 并再次确认。此前直接在 3 A Rp 下 toggle 会把 Ra 电压抬到约 0.33 V 并被误判为 Rd，固件因此在 e-marker 线缆的 VCONN CC 上广播 PD，永远收不到 GoodCRC。
- **输出电压确认**：`VOUT_TPS` 上的 U17 INA226 bus-voltage 寄存器（0x02，1.25 mV/LSB）是输出合同电压的唯一确认来源；5 V 初始输出、各 PDO 转换和 PS_RDY 前都要求 U17 读数落在 `vSrcNew` 的 95%–105% 窗口内。此前 U17 读数偏低（约 0.12–0.39 V）的根因是 `raw * 125` 在 u16 中溢出，改为 u32 换算后 20 V 读数约 19.95 V，与 LoadLynx 外部读数一致。FUSB302 VBUS comparator 仅用于上电前的外部 VBUS 安全预检（VSAFE5），不再用于输出合同电压确认。
- **合同电压窗口与截止时间**：每个 PDO 使用 U17 实测的 `vSrcNew` 窗口（5 V 4.75–5.25 V、9 V 8.55–9.45 V、12 V 11.40–12.60 V、15 V 14.25–15.75 V、20 V 19.00–21.00 V）。发送 PS_RDY 前只校验 TPS55288 无 SCP/OCP/OVP 且 OE 已置位，不再用 VREF 设定点作为电压确认；转换必须在 `tSrcSettle` 275 ms、`tSrcReady` 285 ms 和 `tSrcTransReq` 325 ms 内完成，超时进入故障路径。
- **PD 转换时序**：`send()` 返回时 FUSB302 的 `I_TXSENT` 已确认 Accept 的 GoodCRC；随后等待 30 ms `tSrcTransition`（规范 25–35 ms）再改变 VBUS/限流。TPS55288 的 `VOUT_SR` 显式设为 2.5 mV/µs（规范上限 30 mV/µs）。
- **FPWM 静态调节**：TPS55288 在 PFM 空载/轻载下会把 5 V 档抬到约 5.43–5.47 V、9 V 档抬到约 9.45 V，超出 `vSrcNew` 的 ±5% 窗口；U17 实测 PFM 5 V 为 5431 mV，切回 FPWM 后为 4983 mV。改为全程 FPWM 后空载读数回到约 5.00/9.00/12.00/15.00/20.00 V。该模式也是降压转换时的放电路径，因此不再在合同完成后恢复 PFM。
- **20 V 升压斜坡**：TPS55288 从低电压单步跳到 15/20 V 会在 FUSB302 I2C 上产生瞬态错误（`i2cErr=5`、VBUS 状态读取失败），导致 `vbus_invalid` 或 `ps_rdy` 失败；改为按 2 V 步进、每步等待 5 ms 后，5→20 V、9→20 V、12→20 V、15→20 V 均能稳定建立 20 V 合同。
- **Source_Capabilities 重发**：只在 Advertise/WaitRequest 阶段周期性重发；进入 Ready 后不再主动重发，避免 Sink 反复重新 Request 造成合同循环。
- **LoadLynx 实测（空载协议）**：`/api/v1/pd` 返回 `attached=true` 和 5/9/12/15/20 V 的 `fixed_pdos`（线缆未识别时 3 A，识别 5 A 线缆后 5 A）；逐个请求 5/9/12/15/20 V（500 mA 请求）均建立对应合同；多轮 5↔20 V 与 9/12/15→20 V 切换均 `contract_ready`，Source `fault=none`、`restarts=0`、`i2cErr=0`，LoadLynx `enable=false`（未使能负载）。U17 与 LoadLynx 空载读数一致：5 V 约 4.98–5.01 V、9 V 约 8.98–9.00 V、12 V 约 11.97 V、15 V 约 14.94–14.96 V、20 V 约 19.94–19.97 V；未做带载测试。
- **5 A 线缆发现**：附着后在非 Rd 的 CC 上开启 VCONN，向 SOP' 发送 SVID `0xFF00` 的 Structured VDM Discover Identity；当前 6 A 线缆的 SOP' 返回 Cable VDO `0x00080050`（Vbus Current Handling Capability = 5 A）。未发现 SOP'' 响应时按 PD 一致性测试 `TD.PD.SRC3.E22` 的 SOP' 判定接受 5 A；若 SOP'' 有响应则要求其也报告 5 A，否则回退 3 A。线缆未响应时回退 3 A。
- **5 A 协议合同**：LoadLynx `/api/v1/pd` 返回 5/9/12/15/20 V 各 `max_ma=5000`；逐个请求 pos 2..5 的 5 A 合同均建立（`contract_ma=5000`）。当前阶段不做带载测试，输入保持默认 9 V PPS 1 A；5 A 输出能力受输入功率预算限制，输入预算门控尚未实现。
- **输入预算缺口**：当前 5 A 广告只依据线缆发现，尚未按输入合同功率裁剪 PDO；默认 9 V PPS 1 A 输入不能维持 5 A 输出，输入源最高仅 20 V / 3 A（60 W），因此 20 V / 5 A 满载 100 W 未测。

## Verification Commands

- `shasum -a 256 hardware/tps-husb/netlist.enet`（与上文来源 SHA-256 比对）
- `shasum -a 256 hardware/tps-husb/manufacturing/2026-09-30/*`
- `cmp hardware/tps-husb/netlist.enet hardware/tps-husb/manufacturing/2026-09-30/Netlist_Schematic1_1_2026-09-30.enet`
- `unzip -t hardware/tps-husb/manufacturing/2026-09-30/Gerber_PCB1_1_2026-09-30.zip`
- `python3 .github/scripts/test_tps_husb_power_contract.py`
- 旧版专属文件相对远程主干无差异：

  ```sh
  git fetch origin
  git diff --exit-code origin/main -- \
    hardware/tps-sw hardware/tps-fusb \
    ':(glob)docs/**/*tps-sw*' ':(glob)docs/**/*tps-fusb*' \
    ':(glob)docs/**/*tps-sw*/**' ':(glob)docs/**/*tps-fusb*/**'
  test -z "$(git ls-files --others --exclude-standard -- \
    hardware/tps-sw hardware/tps-fusb \
    ':(glob)docs/**/*tps-sw*' ':(glob)docs/**/*tps-fusb*' \
    ':(glob)docs/**/*tps-sw*/**' ':(glob)docs/**/*tps-fusb*/**')"
  ```

## Remaining Gaps

- 尚未保存可编辑 PCB 源文件、BOM 或贴装文件；Gerber 是制造导出物。
- 独立固件 profile、冷启动、双输入、10 A 热设计、30 V 极限及更高功率的 USB-PD 合同仍未由本次材料证明。
- USB-C 输出 Fixed Source 运行时已在真实 LoadLynx 上完成 5/9/12/15/20 V Fixed PDO 识别、3 A/5 A 空载合同建立和 5 A 线缆发现；按当前阶段要求未做带载测试。尚未用协议分析仪核对全部 PD 时序，也未验证 20 V / 5 A 满载 100 W、输入预算门控和板级热/电气资格。
- LoadLynx 的已发布 `loadlynx pd set` CLI 要求 USB/devd transport，而当前保存设备只有 LAN transport；本次通过 LoadLynx 的 HTTP/Web PD 设置接口切换 PDO，不将该方式视为已发布 CLI 能力。
- PPS Source 与完整 5 A / 100 W 交付仍未实现或验证。

## Related Changes

- `./SPEC.md`
- `./HISTORY.md`
