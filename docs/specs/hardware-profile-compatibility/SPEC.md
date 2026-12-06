# 硬件 profile 与实物匹配合同

> 本文件定义长期合同。落地状态与验证命令见 `IMPLEMENTATION.md`，生命周期与替换关系见 `HISTORY.md`。

## Context and Scope

- Context: 仓库维护 `tps-sw`、`tps-fusb`、`tps-husb` 三个并存的硬件版本，各自使用独立编译期固件 profile。设备需要向主机报告自己是否真的在为目标板运行，否则主机无法区分「能力不支持」与「固件不是为这块板编译的」。
- In scope: profile 身份字段、物理板检出证据、匹配判据、判据不成立时的命令降级边界，以及 `tps-husb` 的检出向量。
- Out of scope: 各 variant 的硬件设计与器件选型；PD 协议栈策略；固件实现细节与寄存器驱动；运行时自动选择 variant。

## Terms and Interfaces

- `compiled profile`: 镜像编译期绑定的硬件版本，是该镜像硬件能力的唯一来源。
- `detected profile`: 固件在固定元件位置上通过只读探针得出的硬件版本结论。
- `profile compatibility`: 二者的关系，取值 `match`、`mismatch`、`not_verified`。
- `input sink TCPC`: 向上游取电的 Type-C 协议端点。
- `output source PHY`: 向下游宣告供电能力的 Type-C 协议端点。
- Interface: 设备 `info` 响应中的 `hardware.compiledProfile`、`hardware.compatibility`、`hardware.discovery` 与 `hardware.hardwareCapabilities` 字段。

## Requirements

### REQ-PROFILE-001

- `compiled profile` MUST 在编译期固定，且 MUST NOT 在运行时被探测结果覆盖。
- Inputs: 固件构建配置。
- Outputs: `hardware.compiledProfile` 报告该固定值。

### REQ-PROFILE-002

- 固件 MUST 以只读探针在固定元件位置收集检出证据，且 MUST NOT 扫描 I²C 地址空间、MUST NOT 写入被测器件。
- Inputs: 已装配元件位置、各自固定地址与身份寄存器。
- Outputs: `hardware.discovery.evidence` 记录每一项证据及其结果。

### REQ-PROFILE-003

- 判别 `input sink TCPC` 身份 MUST 使用该芯片的完整身份寄存器对，MUST NOT 依据单个寄存器的高半字节。
- Inputs: `tps-husb` 的 U10 = `HUSB311BLA`。
- Outputs: 正向判据为成对比较 `VENDOR_ID`/`PRODUCT_ID`，期望值见 [HUSB311 数据手册摘录](../../datasheets/husb311-datasheet.md)。

### REQ-PROFILE-004

- `tps-husb` 的检出向量 MUST 至少包含 `HUSB311BLA` 与 `FUSB302B` 两条 input/output 角色证据。
- Inputs: `tps-husb` 网表中的可寻址元件。
- Outputs: 两条 I²C 身份证据，分别取自 U10（HUSB311BLA）与 U11（FUSB302BMPX）。

### REQ-PROFILE-005

- `profile compatibility` MUST 只有 `match` 允许执行改变硬件状态的命令；`mismatch` 与 `not_verified` MUST 只放行只读身份与诊断。
- Inputs: 检出状态与 `compiled profile`。
- Outputs: 降级时返回明确错误码。

### REQ-PROFILE-006

- `detected profile` MUST 只用于决定 `compiled profile` 能否行动，不得参与能力推导。
- Inputs: 检出结论。
- Outputs: `hardware.hardwareCapabilities` 与检出结论无关。

### REQ-PROFILE-007

- 三值兼容状态 MUST 与既有能力三值语义保持一致：`not_verified` 不得表述为 `unsupported`。
- Inputs: `profile compatibility` 取值。
- Outputs: 面向用户的文案与 CLI 行为区分「证据不足」与「明确不支持」。

## Verification

### VER-PROFILE-001

- Method: 审查构建设置与 `info` 输出，确认 `compiled profile` 不受运行时探测影响。
- covers: `REQ-PROFILE-001`
- Pass condition: 更换板上器件后，`compiled profile` 不变；探测结论只影响 `compatibility`。

### VER-PROFILE-002

- Method: 对探针实现做静态审查，在实物总线上抓包，并检查 `info` 的 `hardware.discovery.evidence`。
- covers: `REQ-PROFILE-002`
- Pass condition: 探针只访问固定地址与只读寄存器，无地址扫描、无写入；`hardware.discovery.evidence` 为每一项证据记录其地址、结果与稳定性。

### VER-PROFILE-003

- Method: 对照 `tps-husb` 网表与 `docs/datasheets/husb311-datasheet.md` 检查地址与身份寄存器。
- covers: `REQ-PROFILE-003`
- Pass condition: 判据为成对比较，代码中不存在高半字节判别，且使用的地址与期望值同数据手册摘录一致。

### VER-PROFILE-004

- Method: 在 `tps-husb` 实物板上验证两条证据均为正向。
- covers: `REQ-PROFILE-004`
- Pass condition: `U10` 返回其 `VENDOR_ID`/`PRODUCT_ID`，`U11` 返回 FUSB302B 家族 ID，检出结论为 `tps-husb`。

### VER-PROFILE-005

- Method: 分别在匹配、不匹配与 `not_verified` 的目标上执行一条改变硬件状态的命令，并在每个非匹配目标上执行一条只读身份或诊断命令。
- covers: `REQ-PROFILE-005`
- Pass condition: 匹配时命令生效；不匹配与未验证时改变状态的命令被拒绝并返回规范定义的错误码，只读命令仍可用。

### VER-PROFILE-006

- Method: 固定同一 `compiled profile` 镜像，分别在检出为 `match`、`mismatch` 与 `not_verified` 的板上读取 `hardware.hardwareCapabilities`；再换一个 `compiled profile` 镜像重测。
- covers: `REQ-PROFILE-006`
- Pass condition: 同一镜像在三种检出结论下的能力集合完全相同；换镜像后能力集合随镜像变化。

### VER-PROFILE-007

- Method: 检查 CLI 与 Web 对 `not_verified` 的呈现。
- covers: `REQ-PROFILE-007`
- Pass condition: `not_verified` 不被呈现为 `unsupported`，且两者文案可区分。

## Related ADRs

None

## References

- `./IMPLEMENTATION.md`
- `./HISTORY.md`
- [`docs/datasheets/husb311-datasheet.md`](../../datasheets/husb311-datasheet.md)
- [`docs/specs/tps-husb-dual-pd-hardware/SPEC.md`](../tps-husb-dual-pd-hardware/SPEC.md)
