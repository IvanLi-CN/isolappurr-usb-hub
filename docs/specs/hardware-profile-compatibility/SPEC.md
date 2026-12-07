# 硬件 profile 与实物匹配合同

> 本文件定义长期合同。落地状态与验证命令见 `IMPLEMENTATION.md`，生命周期与替换关系见 `HISTORY.md`。

## Context and Scope

- Context: 仓库维护 `tps-sw`、`tps-fusb`、`tps-husb` 三个并存的硬件版本；每个变体的固件镜像绑定一个独立的编译期 profile。设备需要向主机报告自己是否真的在为目标板运行，否则主机无法区分「能力不支持」与「固件不是为这块板编译的」。
- In scope: profile 身份字段、物理板检出证据、匹配判据、判据不成立时的命令降级边界，以及 `tps-husb` 的检出向量。
- Out of scope: 各 variant 的硬件设计与器件选型；PD 协议栈策略；固件实现细节与寄存器驱动；运行时自动选择 variant。

## Terms and Interfaces

- `compiled profile`: 镜像编译期绑定的硬件版本，是该镜像硬件能力的唯一来源。
- `detected profile`: 固件在固定元件位置上通过只读探针得出的硬件版本结论。
- `profile compatibility`: 二者的关系，取值 `match`、`mismatch`、`not_verified`。
- `input sink TCPC`: PD 策略由 MCU 执行的变体的上游 Type-C 协议端点。
- `output source PHY`: PD 策略由 MCU 执行的变体的下游协议端点。
- `U10`: `tps-husb` 的 `input sink TCPC`，型号 `HUSB311BLA`；地址与身份寄存器期望值见 [HUSB311 数据手册摘录](../../datasheets/husb311-datasheet.md)。
- `discovery evidence item`: 单个被探测位置的检出结果，含 `location`（固定元件位置标识，取自 `U10`、`U11`、`U17`）、`address`（7 位 I²C 地址）、`result`（身份判定，取值域为 `husb311`、`fusb302b`、`ina226`、`absent`；无法判定时取 `absent`）、`stable_reads`（连续一致读次数，`result` 为 `absent` 时为 0）。
- `refusal code`: 非 `match` 状态下拒绝改变硬件状态的命令时返回的错误码，恒为 `safe_mismatch`，且 `retryable` 为 false。
- Interface: 设备 `info` 响应中的 `hardware.compiledProfile`、`hardware.compatibility`、`hardware.discovery` 与 `hardware.hardwareCapabilities` 字段。

## Requirements

### REQ-PROFILE-001

- `compiled profile` MUST 在编译期固定，且 MUST NOT 在运行时被探测结果覆盖。
- Inputs: 固件构建配置。
- Outputs: `hardware.compiledProfile` 报告该固定值。

### REQ-PROFILE-002

- 固件 MUST 以只读探针在固定元件位置收集检出证据，且 MUST NOT 扫描 I²C 地址空间、MUST NOT 写入被测器件。
- Inputs: 已装配元件位置、各自固定地址与身份寄存器。
- Outputs: `hardware.discovery.evidence` 为每个被探测位置记录一项 `discovery evidence item`。

### REQ-PROFILE-003

- `tps-husb` 的 `input sink TCPC`（U10）身份判别 MUST 使用完整身份寄存器对，MUST NOT 依据该芯片单个寄存器的高半字节。
- Inputs: U10 的地址与身份寄存器期望值（见数据手册摘录）。
- Outputs: 正向判据为 `VENDOR_ID`/`PRODUCT_ID` 成对比较。

### REQ-PROFILE-004

- `tps-husb` 的检出向量 MUST 至少包含 `HUSB311BLA` 与 `FUSB302B` 两条 input/output 角色证据。
- Inputs: `tps-husb` 网表中的可寻址元件。
- Outputs: 两条 I²C 身份证据，分别取自 U10（HUSB311BLA）与 U11（FUSB302BMPX）。

### REQ-PROFILE-005

- `profile compatibility` MUST 只有 `match` 允许执行改变硬件状态的命令；`mismatch` 与 `not_verified` MUST 只放行只读身份与诊断。
- Inputs: 检出状态与 `compiled profile`。
- Outputs: 降级时返回 `refusal code`。

### REQ-PROFILE-006

- `detected profile` MUST 只用于决定 `compiled profile` 能否行动，不得参与能力推导。
- Inputs: 检出结论。
- Outputs: `hardware.hardwareCapabilities` 与检出结论无关。

### REQ-PROFILE-008

- `profile compatibility` 的三值 MUST 由检出结论唯一确定：检出得到唯一且等于 `compiled profile` 的结论时为 `match`；得到唯一但不等于 `compiled profile` 的结论时为 `mismatch`；证据缺失、不足或互相冲突而无法得到唯一结论时为 `not_verified`。
- Inputs: 检出证据集合与 `compiled profile`。
- Outputs: `hardware.compatibility` 的取值。

### REQ-PROFILE-007

- `not_verified` MUST NOT 被呈现为能力 `unsupported`，其文案 MUST 与 `unsupported` 可区分。
- Inputs: `profile compatibility` 取值。
- Outputs: CLI 与 Web 上的呈现文案。

## Verification

### VER-PROFILE-001

- Method: 审查构建设置与 `info` 输出，确认 `compiled profile` 不受运行时探测影响。
- covers: `REQ-PROFILE-001`
- Pass condition: 更换板上器件后，`hardware.compiledProfile` 与 `hardware.hardwareCapabilities` 不变；探测结论只改变 `compatibility` 与 `discovery` 报告。

### VER-PROFILE-002

- Method: 对探针实现做静态审查，在实物总线上抓包，并检查 `info` 的 `hardware.discovery.evidence`。
- covers: `REQ-PROFILE-002`
- Pass condition: 探针只访问固定地址与只读寄存器，无地址扫描、无写入；`hardware.discovery.evidence` 的每一项都是完整的 `discovery evidence item`。

### VER-PROFILE-003

- Method: 对照 `tps-husb` 网表与 `docs/datasheets/husb311-datasheet.md` 检查地址与身份寄存器。
- covers: `REQ-PROFILE-003`
- Pass condition: U10 判据为成对比较，代码中不存在针对 U10 的高半字节判别，且使用的地址与期望值同数据手册摘录一致。

### VER-PROFILE-004

- Method: 在 `tps-husb` 实物板上验证两条证据均为正向。
- covers: `REQ-PROFILE-004`
- Pass condition: `U10` 返回其 `VENDOR_ID`/`PRODUCT_ID`，`U11` 返回 FUSB302B 家族 ID；`compiled profile` 为 `tps-husb` 时 `hardware.compatibility` 为 `match`。

### VER-PROFILE-005

- Method: 分别在匹配、不匹配与 `not_verified` 的目标上执行一条改变硬件状态的命令，并在每个非匹配目标上执行一条只读身份或诊断命令、一条既非身份也非诊断的只读命令。
- covers: `REQ-PROFILE-005`
- Pass condition: 匹配时命令生效；不匹配与未验证时改变状态的命令被拒绝并返回 `safe_mismatch`（`retryable` 为 false）；只读身份与诊断命令可用，其余命令同样被拒绝。

### VER-PROFILE-006

- Method: 固定同一 `compiled profile` 镜像，分别在检出为 `match`、`mismatch` 与 `not_verified` 的板上读取 `hardware.hardwareCapabilities`；再换一个 `compiled profile` 镜像重测。
- covers: `REQ-PROFILE-006`
- Pass condition: 同一镜像在三种检出结论下的能力集合完全相同；换镜像后能力集合随镜像变化。

### VER-PROFILE-007

- Method: 检查 CLI 与 Web 对 `not_verified` 的呈现。
- covers: `REQ-PROFILE-007`
- Pass condition: `not_verified` 不被呈现为 `unsupported`，且两者文案可区分。

### VER-PROFILE-008

- Method: 构造四类目标——证据完整且与镜像一致、证据完整但与镜像不一致、证据部分缺失（缺少一条角色证据）、证据互相冲突（同一角色出现两个不一致的身份结论）——各读取一次 `hardware.compatibility`。
- covers: `REQ-PROFILE-008`
- Pass condition: 四类目标依次得到 `match`、`mismatch`、`not_verified`、`not_verified`。

## Related ADRs

None

## References

- `./IMPLEMENTATION.md`
- `./HISTORY.md`
- [`docs/datasheets/husb311-datasheet.md`](../../datasheets/husb311-datasheet.md)
- [`docs/specs/tps-husb-dual-pd-hardware/SPEC.md`](../tps-husb-dual-pd-hardware/SPEC.md)
