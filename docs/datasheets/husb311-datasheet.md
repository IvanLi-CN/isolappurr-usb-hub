# HUSB311 USB Type-C 端口控制器（TCPC）关键事实

本文件只摘录 `tps-husb` 板 U10 所需的寄存器与电气事实，不替代厂商手册。
来源为 Hynetek HUSB311 Rev. 2.6（2023-03），由本版网表中 U10 记录的
LCSC 数据手册链接取得：<https://item.szlcsc.com/datasheet/HUSB311BLA/8528255.html>。
FUSB302B 地址对照取自 onsemi FUSB302B/D Rev. 5 Table 15。

## 器件身份与订购型号

| 订购型号 | 封装 | 7 位 I²C 地址 |
| --- | --- | --- |
| `HUSB311BLA` | QFN-14L，2.5 × 2.5 mm，0.5 mm 间距 | **0x4E** |
| `HUSB311_ELA` | QFN-14L | 0x3E |
| `HUSB311_ACC` | WLCSP-9B | 0x4E |
| `HUSB311_DCC` | WLCSP-9B | 0x3E |

- 地址**不可由引脚配置**：两种封装都没有 ADDR 引脚，地址由订购型号固定。

## 与 FUSB302B 的地址关系

| 器件 | 7 位地址 |
| --- | --- |
| `FUSB302BUCX` / `FUSB302BMPX` / `FUSB302BVMPX` | 0x22 |
| `FUSB302B01MPX` | 0x23 |
| `FUSB302B10MPX` | 0x24 |
| `FUSB302B11MPX` | 0x25 |
| `HUSB311BLA` | 0x4E |

两组地址无交集。因此 `tps-husb` 的 U10（0x4E）与 U11（0x22）**可以**共存于
同一物理总线；这与 `tps-fusb` 必须把两颗 FUSB302B 分到不同总线的约束不同。

## 身份寄存器

16 位寄存器以低字节地址连续读取。

| 地址 | 寄存器 | 复位值 | 说明 |
| --- | --- | --- | --- |
| `0x00`/`0x01` | `VENDOR_ID` | **0x2E99** | 0x99 在 0x00，0x2E 在 0x01 |
| `0x02`/`0x03` | `PRODUCT_ID` | **0x0311** | 0x11 在 0x02，0x03 在 0x03 |
| `0x04`/`0x05` | `DEVICE_ID` | 0x0000 | 全零 |
| `0x06` | `USBTYPEC_REV` | 0x11 | Type-C 1.1 |
| `0x08` | `USBPD_REV_VER` | 0x11 | PD 1.1（接口） |
| `0x09` | `USBPD_REV` | 0x20 | PD Revision 2.0 |

**正向识别判据**：`VENDOR_ID == 0x2E99 && PRODUCT_ID == 0x0311`。

必须使用 16 位成对比较。只用高半字节判断是危险的：HUSB311 的
`0x00 == 0x99`，`0x99 & 0xF0 == 0x90`，恰好落在 FUSB302B 家族 ID 的
`0x9x` 判定区间内。凡是在偏移 `0x00` 上套用「高半字节等于 0x9」的探测器，
都会把 HUSB311 误判为 FUSB302B。

## Sink 驱动所需的寄存器块

| 功能 | 寄存器 |
| --- | --- |
| 告警 | `0x10 ALERTL`、`0x11 ALERTH`，写 1 清零；`0x12`/`0x13` 为掩码 |
| 角色与 CC | `0x1A ROLE_CONTROL`（b1:0 = 01 Rp / **10 Rd** 作 sink）、`0x19 TCPC_CONTROL`（b0 PLUG_ORIENT，b1 BIST） |
| CC 状态 | `0x1D CC_STATUS`（b4 Connect_RESULT：0 = Rp/源，1 = Rd/宿；b3:2 CC2、b1:0 CC1 档位） |
| VBUS 存在 | `0x1E POWER_STATUS`（b3 VBUS_PRESENT_DETC，b2 边沿版，阈值 4 V 置位 / 3.8 V 释放；b6 TCPC_INITIAL） |
| RX 缓冲 | `0x30 RX_BYTE_COUNT`、`0x31 RX_BUF_FRAME_TYPE`、`0x32`/`0x33` 报文头、`0x34`–`0x4F` 七个 32 位数据对象 |
| TX 缓冲 | `0x50 TX_BUF_FRAME_TYPE`（b5:4 重试次数，b2:0 帧类型）、`0x51 TX_BYTE_COUNT`、`0x52`/`0x53` 报文头、`0x54`–`0x6F` |
| VCONN | `0x1C POWER_CONTROL`（b1 VCONN_POWER_SPT，b0 EN_VCONN；sink 保持 0） |
| 故障 | `0x1F FAULT_STATUS`（b7 VCON_OV、b1 VCON_OC、b0 I2C_ERROR） |
| 接收使能 | `0x2F RECEIVE_DETECT`（b6..b0 分别使能 Cable Reset / Hard Reset / SOP''/SOP'/SOP''_DB/SOP'_DB/SOP） |
| 命令 | `0x23 COMMAND`：仅接受 0x99 Look4Connection、0xAA RxOneMore、0xDD ResetTransmitBuffer、0xEE ResetReceiverBuffer |

## 能力边界（决定哪些固件假设不成立）

- **无 VBUS ADC、无电流测量寄存器**。只有 4 V / 3.8 V 的 VBUS 存在比较器。
  输入侧电压与电流必须由外部器件测量；本版没有为 `PDIN` 布置 INA226。
- **无复位寄存器**。只有上电复位和两个 FIFO 指针复位命令；异常恢复只能
  依赖断电重新上电。
- **无 RESET / EN / ADDR 引脚**，QFN-14L 第 8 脚仅为 NC。
- 手册声称支持 PD 3.0、最高 100 W；`USBPD_REV = 0x20`。
- **未提及 PD 3.1 / EPR / AVS**，也未提及 PPS。TCPC 是物理层，PPS 属于
  TCPM 策略；不得把 PPS 能力写在本芯片名下。

## 电气与引脚

- `VBUS` 绝对最大 **30 V**（−0.3 V 至 30 V）；`CC1`/`CC2` 绝对最大 24 V；
  `VDD`/`VCONN`/`INT_N`/`SCL`/`SDA` 绝对最大 6 V。
- `VDD` 工作 3.0–5.5 V，UVLO 上升 2.7 V、下降 2.64 V。
- QFN-14L 引脚：1/14 `CC2`，2 `VBUS`，3/4 `VDD`，5 `INT_N`（开漏低有效），
  6 `SCL`（50–1000 kHz），7 `SDA`，8 `NC`，9 `GND`，10/11 `CC1`，
  12/13 `VCONN`（3.3–5.5 V，0–600 mA）。
- VCONN 过流阈值 650 mA；BMC 270–330 kbps；Rd 为 4.6/5.1/5.6 kΩ。
- 死电池模式下两个 CC 都呈现 Rd，且 `VDD` 有效前寄存器不可访问。

## 手册自身的不一致（实现时不得据此推断）

1. `POWER_STATUS[3:2]` 的描述引用了 `0x90[1]`，但该寄存器不在 Table 7 中，
   寄存器表止于 `0x6F`，`0x20`–`0x22` 标为保留。不能在固件里按描述去访问 `0x90`。
2. 电气表列出「VBUS Measure Range 4–22 V」，但寄存器表中没有可读取该结果的
   寄存器；`VBUS_MEASURE_ALARM`（`0x25` b2）与 `VBUS_VOL_MONITOR`（`0x1C` b6）
   均标注 Not Supported。
3. `ALERTL` b7 `ALARM_VBUS_VOLTAGE_H` 标注 Not Support。

## 引用

- `docs/netlist/tps-husb-checklist.md`
- `docs/mcu-resource-allocation-tps-husb.md`
- `docs/specs/hardware-profile-compatibility/SPEC.md`
