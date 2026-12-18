# `tps-husb` 双 PD 电源路径硬件实现状态

> 规范以 `./SPEC.md` 为准；本文记录当前可验证的落地范围。

## Current Status

- Implementation: 网表与 Gerber 制造文件已保存在本版目录；`tps-husb` Fixed Source runtime 已接入 I2C1 上的 U11 FUSB302、I2C0 上的 TPS55288/GPIO36/37，并补齐 detach、Hard Reset、VBUS 安全检查、FUSB PHY 发送结果诊断和 Source_Capabilities 周期性重发。当前已修复 VBUS comparator 切换后的测量稳定时间问题，真实 PD sink 仍未返回 GoodCRC；PPS 与超过首阶段能力的 5 A / 100 W 仍属于后续能力交付。
- Lifecycle: active
- Catalog note: 独立新增版本，不替代 `tps-fusb` 或 `tps-sw`。

## Implementation Coverage

- `REQ-HUSB-001`: `hardware/tps-husb/netlist.enet` 与本版文档和目录索引；源文件 SHA-256 为 `4dbb26d6a1d2dcb6d5ce968be72b4398958bac0b4d9f2919fa8c7dfe0e94ff2a`。
- `REQ-HUSB-002`: 本版网表与 `docs/tps-husb-hardware-design.md` 描述 U10/U11/U14 分工及保留的 R28/R30。
- `REQ-HUSB-003`: `docs/tps-husb-input-power-path-selection.md` 记录 DC/USB 拓扑和 `DC_CE` 极性。
- `REQ-HUSB-004`: `docs/mcu-resource-allocation-tps-husb.md` 与 `docs/netlist/tps-husb-checklist.md` 记录 RN4 默认态和 GPIO/I2C 归属。
- `REQ-HUSB-005`: `hardware/tps-husb/manufacturing/2026-09-30/` 保存网表与 Gerber ZIP 原始字节；`MANIFEST.md` 记录 SHA-256、来源关系和导出物边界。
- `REQ-HUSB-006`: 规格已冻结为输出 Fixed PDO 5/9/12/15/20 V，首阶段上限为 3 A / 60 W；`pd_source` 核心策略和 `tps-husb` Source runtime 已形成代码闭环，仍需协议分析仪、负载和板级故障验证。
- `REQ-HUSB-007`: 最终目标已冻结为 Fixed + PPS Source；PPS 范围、100 W 总功率边界、5 A 线缆身份、输入预算、板级资格、PS_RDY 成功边界和保守回退规则见 `SPEC.md`。PPS 及 5 A / 100 W 功率路径当前仍未实现或验证。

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

本次周期性掉电分为两个可复现阶段：此前 FUSB302 在从 CC 测量切换到 VBUS comparator 后立即读取，导致 `fault=vbus_invalid`，即使 LoadLynx 短暂测到约 5 V 也会被固件主动关断；加入 2 ms 测量稳定等待后，硬件快照出现 `STATUS0=0xA0`（VBUSOK 与 COMP 均置位），该门限不再是当前失败点。

最新烧录版本在 LoadLynx 输出启用后能够保持约 5 V：Source 进入 `vbus_5v` 并检测到 `phyStatus=0xA0280C00`，随后把 Source Capabilities 写入 FUSB302 FIFO，并按固定间隔重发；LoadLynx 当前 Wi-Fi transport 不允许通过已发布 CLI 执行 `pd set`，其 `/api/v1/pd` 仍为 `attached=false`、`fixed_pdos=[]`，FUSB302 没有报告 `I_TXSENT`/GoodCRC（当前快照 `txError=2` 表示发送等待超时）。Source 不再因单次无 GoodCRC 立即关断 VBUS，但真实 PDO 仍未被 sink 识别。

当前 LoadLynx 在启用约 100 mA 负载时持续观察到约 5 V，Source `restarts=0`、`fault=none`，最终已关闭负载输出；但 LoadLynx 仍没有形成 PD attach，5 V Fixed PDO 识别、5/9/12 V 合同和稳态负载能力仍未通过。

更换前的排查顺序是 VSYS → U6 使能分压 → L4/`+5V`，而不是 PD 固件。

- **VBUS_TPS 不能单独作为有电证据**：它是 Q6 之后的节点，变换器停机后残存电荷会把 FUSB302 比较器长期维持在 vSafe5 以上；输出有效性判断同时需要 U17 实测的 `VOUT_TPS`。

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
- 独立固件 profile、冷启动、双输入、10 A 热设计、30 V 极限及 USB-PD 合同的实物验证状态未由本次材料证明。
- USB-C 输出 Fixed Source 运行时已通过代码构建、FUSB302 FIFO 发送路径、真实板级 VBUS comparator 检查和无 GoodCRC 时保持 5 V 的安全复测；真实 sink 的 GoodCRC、Source Capabilities 解析、5 V Fixed 合同及后续电压档位仍未完成。PPS Source、5 A / 100 W 功率路径、线缆能力识别和热验证仍未完成。
- LoadLynx Wi-Fi 当前只能通过已发布 CLI 读取状态和控制负载；`loadlynx pd set` 明确要求 USB/devd transport，当前保存设备只有 LAN transport，因此不能用合规的用户工具路径激活 PD sink。未将 FUSB302 的 FIFO 写入、无 GoodCRC 的发送等待超时或 LoadLynx 5 V 读数计作 PD Fixed 通过。
- 9 V/12 V Fixed PDO 尚未形成合同；PPS 与 5 A / 100 W 目标继续保持未验证状态。

## Related Changes

- `./SPEC.md`
- `./HISTORY.md`
