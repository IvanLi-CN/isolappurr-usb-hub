# USB-C 输入 PD 手动请求（#hk3mv）

## 状态

- Status: 进行中
- Created: 2026-12-12
- Last: 2026-12-12

## 背景 / 问题陈述

`tps-husb` 的输入侧 PD 策略目前写死在固件里：优先请求 PPS 9V/1A，回退固定 9V/1A。这套策略能让板子稳定取电，但作为验证手段不够——无法验证其它电压档位下的行为，也无法在 bring-up 阶段探测源的实际能力边界。

输入侧的关键结构是：HUSB311BLA 是纯 PHY，PD 协商完全由 MCU 上的策略引擎完成。因此 MCU 具备任意指定档位的能力，限制只在固件没有暴露入口。

本规格定义一个手动指定输入 PD 合同的能力：主机（CLI / Web / Desktop）可以通过 devd 指示设备请求指定的协议类型与电压电流，并可随时清除回到默认策略。

## 目标 / 非目标

### Goals

- 主机可指定输入 PD 合同：`fixed` 或 `pps`，附带电压与可选电流。
- 设备按指定参数在源声明的 PDO 中匹配并请求；匹配不到时明确失败。
- 手动模式保持到显式清除或设备断电。
- 手动 PPS 合同继续按周期刷新（keep-alive），使用用户指定的电压；周期由策略引擎自带的 `SinkPPSPeriodic`（5 秒）驱动。
- 默认策略（PPS 9V → fixed 9V）在未进入手动模式时保持不变。

### Non-goals

- 不做超压保护；实际可达上限由源声明的 SPR PDO 决定，固件只把受理窗口限制在 PD 3.0 SPR（≤21000 mV），因为本版没有 EPR 路径。保留 5000 mV 的**下限**，因为低于它板子会掉电。不引入额外的确认参数。
- 不把手动档位写入 EEPROM U21。
- 不在第一版提供 Web / Desktop 图形界面。
- 不改变输出侧（TPS55288 / SW2303）的 `power.*` 控制语义。
- 不为 `tps-sw`（CH224Q 自主控制器）或 `tps-fusb` 提供同等能力。

## 范围（Scope）

### In scope

- 固件：输入 PD 目标档位的运行时状态、匹配逻辑、`SelectCapability` 参数化、keep-alive 电压来源。
- 固件：新增 JSONL 方法 `input.pd_get` / `input.pd_set` / `input.pd_clear` / `input.pd_reset`。
- devd：新增 IPC 方法 `device.input.pd_*`，转发到设备 JSONL。
- CLI：新增 `isolapurr input pd-set|pd-get|pd-clear|pd-reset` 子命令。
- 状态暴露：当前请求、实际合同、手动标记、keep-alive 计数、源 PDO 解码列表。

### Out of scope

- `docs/specs/tps-husb-dual-pd-hardware/SPEC.md` 中已冻结的硬件侧事实。
- `docs/specs/tps-fusb-firmware-hardware-discovery/SPEC.md` 中的 profile 匹配合同。
- EEPROM U21 的任何读写路径。
- EPR（>20V）支持。本次只覆盖 PD 3.0 fixed 与 SPR PPS；EPR 需要额外的 `Enter_EPR_Mode` 流程，属独立工作项。

## 领域术语

- **输入 PD 合同**：设备作为 sink 与上游源达成的供电约定，含协议类型、电压、电流。
- **目标档位**：主机要求设备去请求的档位，是一个请求意图，不代表源已接受。
- **手动模式**：设备按目标档位而非默认策略工作的状态。
- **自动模式**：设备按默认策略工作的状态；手动模式清除后回到此状态。
- **降级**：手动档位在重新评估能力时已不再被源支持，设备临时改用该协议下最接近的合法档位并计入 `refreshFailures`。keep-alive 被源 `Reject` 时设备重试同一档位，不静默改电压。

## 需求（Requirements）

### MUST

- `input.pd_set` 接受 `protocol`（`fixed` | `pps`）、`voltage_mv`（整数）、可选 `current_ma`（整数）。
- `current_ma` 省略时，取匹配到的 PDO 声明的最大电流。
- 固件必须在源声明的 PDO 中匹配目标档位：
  - `fixed` 要求存在电压等于 `voltage_mv` 的 fixed PDO。
  - `pps` 要求存在某个 APDO，使 `min_mv <= voltage_mv <= max_mv` 且 `current_ma <= apdo_max_ma`。
- 匹配失败必须返回 `pdo_unavailable`，并在错误详情中带上源实际支持的档位列表。
- 协议与源声明不匹配时（要 fixed 但源只有 PPS，或反之）返回 `protocol_mismatch`。
- `input.pd_set` 成功进入手动模式，保持到 `input.pd_clear` 或设备断电。
- 手动模式下手动 PPS 合同必须继续按策略引擎的 `SinkPPSPeriodic`（5 秒，规范上限 10 秒）刷新，刷新使用用户指定的电压。
- PD 合同中断后，手动模式自动重连，仍使用用户设定的档位。
- `input.pd_clear` 必须立即回到自动模式并重新请求默认档位，不得等待下次自然重连。
- `input.pd_reset` 保持当前档位不变，仅让该档位重新走一次能力选择与请求。
- `input.pd_get` 必须同时报告：请求的目标档位、实际建立的合同、是否为手动模式、keep-alive 计数、源 PDO 解码列表、最后修改者。
- 手动档位仅保存在内存，不得写入 EEPROM U21。
- 非 `board_tps_husb` 构建调用 `input.pd_*` 必须返回 `not_supported` 并说明原因，不得静默成功。

### SHOULD

- `input.pd_get` 返回的 PDO 列表使用解码后形式，而非原始位。
- 手动模式下每次收到源对 Request 的 `Reject` 都计入 `refreshFailures`，便于判断源是否在拒绝该档位。

### MAY

- 后续在 Web / Desktop 提供档位选择界面。

## 接口

### 固件 JSONL 方法

```json
{"id":"1","method":"input.pd_set","params":{"protocol":"pps","voltage_mv":9020,"current_ma":1000}}
{"id":"2","method":"input.pd_get"}
{"id":"3","method":"input.pd_clear"}
{"id":"4","method":"input.pd_reset"}
```

`input.pd_get` 的 `result` 至少包含：

```json
{
  "manual": true,
  "target": { "protocol": "pps", "voltage_mv": 9020, "current_ma": 1000 },
  "contract": {
    "status": "contract_9v_pps_1a",
    "protocol": "pps",
    "voltage_mv": 9020,
    "current_ma": 1000
  },
  "keepaliveCount": 11,
  "refreshFailures": 0,
  "sourcePdos": [
    { "kind": "fixed", "voltage_mv": 5000, "max_ma": 3000 },
    { "kind": "pps", "min_mv": 3300, "max_mv": 21000, "max_ma": 3000 }
  ]
}
```

`contract.status` 沿用既有 `SinkStatus` 词表，其名称固定为 9 V 时代的写法；实际电压与电流以同级的 `protocol` / `voltage_mv` / `current_ma` 为准。

### devd IPC

- `device.input.pd_set` / `device.input.pd_get` / `device.input.pd_clear` / `device.input.pd_reset`
- 命名遵循既有 `device.<domain>.<action>` 约定；`input` 与输出侧的 `power` 对偶。

### CLI

```
isolapurr input pd-set --protocol pps --voltage-mv 9020 [--current-ma 1000]
isolapurr input pd-get
isolapurr input pd-clear
isolapurr input pd-reset
```

### 错误码

| 码 | 含义 |
|---|---|
| `pdo_unavailable` | 源不支持该档位 |
| `out_of_range` | `voltage_mv` 低于 5000 mV 或高于 21000 mV（PD 3.0 SPR 上限，EPR 不在范围内）；`current_ma` 高于 5000 |
| `protocol_mismatch` | 请求协议与源声明不符 |
| `contract_failed` | 请求被拒且降级失败 |
| `not_supported` | 当前 profile 不支持该能力 |
| `safe_mismatch` | 既有：profile 未匹配，硬件命令被拒 |

## 验收标准

- 在 `tps-husb` 实机上，`pd_set` 指定固定 12V 后，PD 电源显示输出 12V。
- 指定 PPS 9V 后，合同建立且 `keepaliveCount` 持续增长。
- 指定源不支持的档位（如固定 7V）返回 `pdo_unavailable`，错误详情含源支持的档位。
- 指定低于 5000 mV 的档位（如 PPS 3.3V）返回 `out_of_range`，且不改变当前合同、不掉电。
- `pd_clear` 后立即回到 9V，无需等待。
- 手动档位断电重启后不保留，回到默认 9V 策略。
- `tps-fusb` / `tps-sw` 构建调用任一 `input.pd_*` 返回 `not_supported`。
- 手动 PPS 模式下断开源再插回，自动重连到用户设定档位。

## 风险与注意事项

- 固件侧无法测量 `PDIN` 实际电压。网表确认 U17 的 VBUS 接 `VOUT_TPS`、U13 的 VBUS 接 `P1_VBUS`，两颗 INA226 都在输出侧，输入侧没有测量点。因此“源是否真的输出了目标电压”只能由操作者从 PD 电源显示核对。
- 不设 20 V 以上的电压上限是明确决定。操作者可使用任何源支持的 SPR 档位；实际可达上限由源声明的 PDO 决定。
- 5000 mV 下限来自实测：请求 PPS 3.3V 会让 S3 掉电约 15 秒，直到源撤回合同回到 5V 才自恢复。低于 5V 的请求在进入协商流程前就被拒绝。
- 手动模式下合同中断会自动重连，若源侧不稳定可能表现为反复重协商。`refreshFailures` 用于观测此类情况。

## 实施计划

1. 固件：把硬编码的 `InputEvent::UsbContract9V1A` 改为可参数化的目标档位状态。
2. 固件：在 `request()` 中按目标档位匹配 PDO，替换当前的固定 9V / PPS 9V 分支。
3. 固件：PPS keep-alive 交给策略引擎自带的 `SinkPPSPeriodic`（5 秒）；`get_event` 只在主机请求重协商时返回事件，不轮询。
4. 固件：新增 `input.pd_*` JSONL 方法与状态字段。
5. devd：新增 `device.input.pd_*` IPC 转发。
6. CLI：新增 `isolapurr input` 子命令。
7. 实机验证各验收标准。

## 相关文档

- `docs/specs/tps-husb-dual-pd-hardware/SPEC.md`
- `docs/specs/tps-fusb-firmware-hardware-discovery/SPEC.md`
- `docs/adr/0004-input-tcpc-selection.md`
- `docs/datasheets/husb311-datasheet.md`
- `docs/mcu-resource-allocation-tps-husb.md`
