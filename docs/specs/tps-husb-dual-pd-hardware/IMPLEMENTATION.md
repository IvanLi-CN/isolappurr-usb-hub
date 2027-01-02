# `tps-husb` 双 PD 电源路径硬件实现状态

> 规范以 `./SPEC.md` 为准；本文记录当前可验证的落地范围。

## Current Status

- Implementation: 网表与 Gerber 制造文件已保存在本版目录；`tps-husb` Fixed Source runtime 已接入 I2C1 上的 U11 FUSB302、I2C0 上的 TPS55288/GPIO36/37，并完成 Source toggle、CC 方向识别、CC detach 检测、VBUS 安全检查、SOP' 线缆发现、Source_Capabilities 广播、Accept/PS_RDY、Soft Reset 与 Hard Reset 恢复路径和 TPS55288 电压转换。Fixed Source 转换已实现 `tSrcTransition` 等待、TPS55288 2.5 mV/µs 斜率、严格 VBUS 窗口与 `tSrcSettle`/`tSrcReady`/`tSrcTransReq` 截止时间检查，并使用 FPWM 保持空载静态电压在 `vSrcNew` 内。LoadLynx 可完成 5/9/12/15/20 V Fixed PDO 识别与空载合同建立；首阶段板级保守 profile 将 PDO 上限限制为 3 A，5 A 线缆身份只记录、不提高首阶段广告。当前阶段只做协议与空载 sink 电压验证，不做带载测试；PPS、5 A / 100 W 板级资格和 20 V / 5 A 满载 100 W 仍属于后续能力交付。
- Lifecycle: active
- Catalog note: 独立新增版本；当前仅做编译检查，尚未进入 release catalog，不替代 `tps-fusb` 或 `tps-sw`。

## Implementation Coverage

- `REQ-HUSB-001`: `hardware/tps-husb/netlist.enet` 与本版文档和目录索引；源文件 SHA-256 为 `4dbb26d6a1d2dcb6d5ce968be72b4398958bac0b4d9f2919fa8c7dfe0e94ff2a`。
- `REQ-HUSB-002`: 本版网表与 `docs/tps-husb-hardware-design.md` 描述 U10/U11/U14 分工及保留的 R28/R30。
- `REQ-HUSB-003`: `docs/tps-husb-input-power-path-selection.md` 记录 DC/USB 拓扑和 `DC_CE` 极性。
- `REQ-HUSB-004`: `docs/mcu-resource-allocation-tps-husb.md` 与 `docs/netlist/tps-husb-checklist.md` 记录 RN4 默认态和 GPIO/I2C 归属。
- `REQ-HUSB-005`: `hardware/tps-husb/manufacturing/2026-09-30/` 保存网表与 Gerber ZIP 原始字节；`MANIFEST.md` 记录 SHA-256、来源关系和导出物边界。
- `REQ-HUSB-006`: 规格已冻结为输出 Fixed PDO 5/9/12/15/20 V；`pd_source` 核心策略和 `tps-husb` Source runtime 已实现 Fixed PDO、Request 校验、Soft/Hard Reset 与 CC detach 路径，并加入保守输入功率预算（输入合同 × 80% 效率 − 1 W 系统余量）和 3 A / 60 W 板级保守上限；输入预算未知时保持 VBUS/TPS 关闭且不广告。5 A/100 W 仍需后续板级资格 profile。
- `REQ-HUSB-007`: 最终目标已冻结为 Fixed + PPS Source；5 A 线缆身份发现已实现（SOP' Discover Identity + VCONN + Cable VDO 5 A 判定），但首阶段 PDO 上限为 3 A / 60 W；5 A 广告、PPS、板级资格、20 V / 5 A 满载 100 W 与协议分析仪验证仍未完成。

## Output Stage Preconditions

输出口要出电，必须先满足下面这条链路；任何一环不成立，TPS55288 都会在 I2C0 上表现为 NACK，而同一总线上的 U17/U10 仍正常应答，容易被误判为固件缺陷。

- **GPIO 归属与极性**（据 `hardware/tps-husb/netlist.enet` 与 BSS138PS 手册 Table 2：1=S1、2=G1、3=D2、4=S2、5=G2、6=D1）：GPIO36 `TPS_USB_C_VBUS_EN` 拉高 Q7 第二管，使 `VBUS_GATE` 为低、Q6 导通，输出 VBUS 接通；GPIO37 `CE_TPS` 拉高 Q7 第一管，使 `TPS_EN` 拉低、TPS55288 进入 shutdown，拉低 `CE_TPS` 才放开使能。RN4 默认态（GPIO36 低、GPIO37 高）因此是「变换器关闭、VBUS 门断开」。
- **TPS55288 的 VCC 来源**：U14 第 15 脚（MODE）经 R35 = 75.0 kΩ 接地，对应手册 Table 7-2 的 External VCC / `74h` / PFM 档，即 VCC 取板上 `+5V`，不是芯片内部 LDO。
- **`+5V` 的建立条件**：`+5V` 由 U6（TPS62933，L4）从 VSYS 产生，EN 分压 R16/R17 = 330 kΩ/56 kΩ，VSYS 约需 8.5 V 以上；TPS55288 自身 EN 分压 R28/R30 = 200 kΩ/36 kΩ，约需 VSYS 8.1 V 以上。输入 PD 合同低于该门限时，输出口既无 VCC 也无使能。

## Fixed Source 互操作验证

- **CC 方向识别**：FUSB302 Source toggle 阶段使用默认 80 µA Rp；附着后先按 BC_LVL 确认 CC 上是 Rd（5.1 kΩ）而不是 e-marker 线缆的 Ra（1 kΩ），再切换到 3 A Rp 并再次确认。此前直接在 3 A Rp 下 toggle 会把 Ra 电压抬到约 0.33 V 并被误判为 Rd，固件因此在 e-marker 线缆的 VCONN CC 上广播 PD，永远收不到 GoodCRC。
- **输出电压确认**：`VOUT_TPS` 上的 U17 INA226 bus-voltage 寄存器（0x02，1.25 mV/LSB）是输出合同电压的唯一确认来源；5 V 初始输出、各 PDO 转换和 PS_RDY 前都要求 U17 读数落在 `vSrcNew` 的 95%–105% 窗口内。此前 U17 读数偏低（约 0.12–0.39 V）的根因是 `raw * 125` 在 u16 中溢出，改为 u32 换算后 20 V 读数约 19.95 V，与 LoadLynx 外部读数一致。FUSB302 VBUS comparator 仅用于上电前的外部 VBUS 安全预检（VSAFE5），不再用于输出合同电压确认。
- **合同电压窗口与截止时间**：每个 PDO 使用 U17 实测的 `vSrcNew` 窗口（5 V 4.75–5.25 V、9 V 8.55–9.45 V、12 V 11.40–12.60 V、15 V 14.25–15.75 V、20 V 19.00–21.00 V）。发送 PS_RDY 前同时校验 TPS55288 无 SCP/OCP/OVP 且 OE 已置位，并再次读取 U17 确认最终电压仍在窗口内；转换必须在 `tSrcSettle` 275 ms、`tSrcReady` 285 ms 和 `tSrcTransReq` 325 ms 内完成，超时进入故障路径。
- **PD 转换时序**：`send()` 返回时 FUSB302 的 `I_TXSENT` 已确认 Accept 的 GoodCRC；随后等待 30 ms `tSrcTransition`（规范 25–35 ms）再改变 VBUS/限流。TPS55288 的 `VOUT_SR` 显式设为 2.5 mV/µs（规范上限 30 mV/µs）。
- **FPWM 静态调节**：TPS55288 在 PFM 空载/轻载下会把 5 V 档抬到约 5.43–5.47 V、9 V 档抬到约 9.45 V，超出 `vSrcNew` 的 ±5% 窗口；U17 实测 PFM 5 V 为 5431 mV，切回 FPWM 后为 4983 mV。改为全程 FPWM 后空载读数回到约 5.00/9.00/12.00/15.00/20.00 V。该模式也是降压转换时的放电路径，因此不再在合同完成后恢复 PFM。PD 规范不强制 FPWM，只约束 VBUS 静态/瞬态包络；行业存在 FPWM 与 PFM 两种做法。本板因 PFM 空载超出 `vSrcNew` 选择活跃 Source 会话期间保持 FPWM；后续若优化轻载效率，应先验证 `INTFB` 反馈比与转换期 FPWM 方案，不在未验证前恢复 PFM。
- **20 V 升压斜坡**：TPS55288 从低电压单步跳到 15/20 V 会在 FUSB302 I2C 上产生瞬态错误（`i2cErr=5`、VBUS 状态读取失败），导致 `vbus_invalid` 或 `ps_rdy` 失败；改为按 2 V 步进、每步等待 5 ms 后，5→20 V、9→20 V、12→20 V、15→20 V 均能稳定建立 20 V 合同。
- **Source_Capabilities 重试与超时**：首次发送及 GoodCRC 重试按 `tSendSourceCap`（150 ms）最多 3 次；收到 GoodCRC 后在 `AdvertiseCapabilities` 阶段等待 Request，超过 `tSenderResponse`（30 ms）进入 Hard Reset 恢复；进入 Ready 后不再主动重发，避免 Sink 反复重新 Request 造成合同循环。
- **LoadLynx 实测（空载协议）**：`/api/v1/pd` 返回 `attached=true` 和 5/9/12/15/20 V 的 `fixed_pdos`，首阶段 PDO 上限为 3 A，输入预算会进一步裁剪电流；逐个请求各档允许电流均建立对应合同；多轮 5↔20 V 与 9/12/15→20 V 切换均 `contract_ready`，Source `fault=none`、`restarts=0`、`i2cErr=0`，LoadLynx `enable=false`（未使能负载）。U17 与 LoadLynx 空载读数一致：5 V 约 4.98–5.01 V、9 V 约 8.98–9.00 V、12 V 约 11.97 V、15 V 约 14.94–14.96 V、20 V 约 19.94–19.97 V；未做带载测试。
- **5 A 线缆发现**：附着后在非 Rd 的 CC 上开启 VCONN，只向 SOP' 发送 SVID `0xFF00` 的 Structured VDM Discover Identity；PD 规范要求 discovery SVDM REQ 只发往 SOP'，SOP' 的响应视为覆盖两端 Cable Plug，不再查询 SOP''。Cable VDO 按 PD2.0（Discover Identity ECN）与 PD3.x 的 5 对象（20 字节，索引 4）布局解析；PD3.x active 线缆可追加第 6 个对象，Cable VDO 1 仍在索引 4。当前 6 A 线缆的 SOP' 返回 Cable VDO `0x00080050`（Vbus Current Handling Capability = 5 A）。线缆未响应时回退 3 A。
- **首阶段 3 A 上限**：5 A 线缆身份会被发现并记录，但板级保守 profile 将 PDO 电流上限限制为 3 A / 60 W；5 A / 100 W 广告仍需后续板级资格 profile 与实测验证。
- **输入预算门控**：输入预算按上游 `input_pd_contract()` 计算：`input_mw = voltage_mv * current_ma / 1000`，`output_budget = input_mw * 80% - 1000 mW`；预算未知或低于 200 mW 时进入 `input_budget` 故障并保持 VBUS/TPS 关闭且不广告。PDO 电流按 `min(3 A, 60 W / voltage, output_budget / voltage)` 向下取整到 10 mA。默认 9 V / 1 A 输入预算 6200 mW，对应 5/9/12/15/20 V 电流上限约 1240/680/510/410/310 mA；未做带载测试。

## Verification Commands

- `shasum -a 256 hardware/tps-husb/netlist.enet`（与上文来源 SHA-256 比对）
- `shasum -a 256 hardware/tps-husb/manufacturing/2026-09-30/*`
- `cmp hardware/tps-husb/netlist.enet hardware/tps-husb/manufacturing/2026-09-30/Netlist_Schematic1_1_2026-09-30.enet`
- `unzip -t hardware/tps-husb/manufacturing/2026-09-30/Gerber_PCB1_1_2026-09-30.zip`
- `python3 .github/scripts/test_tps_husb_power_contract.py`
- **读取 `pdSource` 诊断**：通过 USB JSONL 发送 `{"id":"...","method":"info","params":{}}` 或 `{"id":"...","method":"diagnostics","params":{}}`，读取 `result.device.pdSource`；`stage`/`fault` 是枚举名，`faultCode` 是数值，`maxCurrentMa` 是 PDO 上限，`inputBudgetMw` 是当前输入功率预算，`contractMv`/`contractMa` 是当前合同，`railMv` 是 U17 INA226 读数，`i2cErr` 是 I2C 错误分类，`restarts` 是 session 重启计数。`stage`/`fault` 枚举定义见 `src/bin/firmware_main/pd_source_status.inc`。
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
- 发布镜像与冷启动、双输入、10 A 热设计、30 V 极限及更高功率的 USB-PD 合同仍未由本次材料证明。
- USB-C 输出 Fixed Source 运行时已在真实 LoadLynx 上完成 5/9/12/15/20 V Fixed PDO 识别、3 A / 60 W profile 上限下的空载合同建立（默认 9 V / 1 A 输入预算下实际电流上限约 1240/680/510/410/310 mA）、输入预算门控和 5 A 线缆发现；按当前阶段要求未做带载测试。尚未用协议分析仪核对全部 PD 时序，也未验证 20 V / 5 A 满载 100 W 与 5 A 板级热/电气资格。
- LoadLynx 的已发布 `loadlynx pd set` CLI 要求 USB/devd transport，而当前保存设备只有 LAN transport；本次通过 LoadLynx 的 HTTP/Web PD 设置接口切换 PDO，不将该方式视为已发布 CLI 能力。
- PPS Source 与完整 5 A / 100 W 交付仍未实现或验证。
- USB5 当前 Fixed Source 报文头仍为 PD 2.0（`SPECREV=01b`）；达到 [ADR 0006](../../adr/0006-usb-interface-spec-baseline.md) 与 `./SPEC.md` 的 USB PD R3.1 V1.8 基线需要 Revision 3.x（`SPECREV=10b`）报文、FUSB302B `Rev30` 验证与 PPS 实现。
- 当前 CI 仅对 `board_tps_husb` 做编译检查；`scripts/build-firmware-profiles.sh`、`just firmware-artifacts` 和 release catalog 仍只打包 `tps-sw` / `tps-fusb`，`tps-husb` 可发布产物待后续接入。

## Related Changes

- `./SPEC.md`
- `./HISTORY.md`
