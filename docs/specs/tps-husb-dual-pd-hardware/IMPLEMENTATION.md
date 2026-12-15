# `tps-husb` 双 PD 电源路径硬件实现状态

> 规范以 `./SPEC.md` 为准；本文记录当前可验证的落地范围。

## Current Status

- Implementation: 网表与 Gerber 制造文件已保存在本版目录；`tps-husb` Fixed Source runtime 已接入 I2C1 上的 U11 FUSB302、I2C0 上的 TPS55288/GPIO36/37，并补齐 detach、Hard Reset 和 VBUS 安全处理，但尚未完成实物互操作与电气验证；PPS 与超过首阶段能力的 5 A / 100 W 仍属于后续能力交付。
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
- USB-C 输出 Fixed Source 运行时已实现但尚未完成板级验证；PPS Source、5 A / 100 W 功率路径、线缆能力识别和热验证仍未完成。

## Related Changes

- `./SPEC.md`
- `./HISTORY.md`
