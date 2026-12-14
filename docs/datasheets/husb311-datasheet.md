# HUSB311 USB Type-C 端口控制器（TCPC）关键事实

本文件是 U10 的寄存器、电气事实、厂商 PD 版本声明与版本差异摘录；权威依据为上文所列厂商手册。
来源为 Hynetek HUSB311 Rev. 2.10（2025-07）：
<https://en.hynetek.com/uploadfiles/site/219/news/ca6ee2a7-7671-4194-9fd0-3f02fd4126ac.pdf>。
本版网表中 U10 记录的数据手册链接指向同一手册的 Rev. 2.6 镜像
（<https://item.szlcsc.com/datasheet/HUSB311BLA/8528255.html>）。两版共有的型号
`HUSB311BLA` / `HUSB311_ACC` 地址同为 0x4E，身份寄存器、报文层字段与 `VBUS`
绝对最大也一致；Rev 2.10 删除了 0x3E 的订购型号并改动多处 `VCONN` 相关条目，
逐项标注见下文与“版本差异”。
FUSB302B 地址对照取自 onsemi FUSB302B/D Rev. 5 Table 15。

## 角色分工

U10 是**纯 PHY**，不承载 PD 策略。手册原文：

> It is a PD PHY level controller … It sends and receives messages constructed
> in the TCPM and places them on the CC connections.

因此 PD 版本、合同类型与电压档位由 TCPM（本版 U19 ESP32-S3）决定；芯片只做
CC 逻辑、BMC 编解码与报文搬运。**不得把厂商的合规声明当作 PHY 的能力上限**。

本板 U10 的实际连接（网表）：`VBUS`=`PDIN`，`VDD`/`VCONN`=`3V3`，
`INT_N`=`INT2`，`SCL`/`SDA`=`SCL2`/`SDA2`。`VBUS` 直连 `PDIN`，中间没有
分压或钳位，因此引脚看到的是完整的上游电压。

## 器件身份与订购型号

| 订购型号 | 封装 | 7 位 I²C 地址 | 版本 |
| --- | --- | --- | --- |
| `HUSB311BLA` | QFN-14L，2.5 × 2.5 mm，0.5 mm 间距 | **0x4E** | Rev 2.6 与 Rev 2.10 |
| `HUSB311_ACC` | WLCSP-9B | 0x4E | Rev 2.6 与 Rev 2.10 |
| `HUSB311_ELA` | QFN-14L | 0x3E | 仅 Rev 2.6 |
| `HUSB311_DCC` | WLCSP-9B | 0x3E | 仅 Rev 2.6 |

- 地址**不可由引脚配置**：两种封装都没有 ADDR 引脚，地址由订购型号固定。

## 与 FUSB302B 的地址关系

| 器件 | 7 位地址 |
| --- | --- |
| `FUSB302BUCX` / `FUSB302BMPX` / `FUSB302BVMPX` | 0x22 |
| `FUSB302B01MPX` | 0x23 |
| `FUSB302B10MPX` | 0x24 |
| `FUSB302B11MPX` | 0x25 |
| `HUSB311BLA` | 0x4E |

两组地址无交集，理论上可共用一条总线；本板没有这样做：U10 在 `SDA2/SCL2`
（I2C0），U11 在 `SDA/SCL`（I2C1）。`tps-fusb` 则是因为两颗 FUSB302B 地址相同
而**必须**分总线。

## 身份寄存器

16 位寄存器以低字节地址连续读取。

| 地址 | 寄存器 | 复位值 | 说明 |
| --- | --- | --- | --- |
| `0x00`/`0x01` | `VENDOR_ID` | **0x2E99** | 0x99 在 0x00，0x2E 在 0x01 |
| `0x02`/`0x03` | `PRODUCT_ID` | **0x0311** | 0x11 在 0x02，0x03 在 0x03 |
| `0x04`/`0x05` | `DEVICE_ID` | 0x0000 | 全零 |
| `0x06` | `USBTYPEC_REV` | 0x11 | Type-C 1.1 |
| `0x08` | `USBPD_REV_VER` | 0x11 | PD 版本 1.1 |
| `0x09` | `USBPD_REV` | 0x20 | PD Revision 2.0 |
| `0x0A`/`0x0B` | `PD_INTERFACE_REV` / `PDIF_REV` | 0x10 | 接口版本 1.0 |

**正向识别判据**：`VENDOR_ID == 0x2E99 && PRODUCT_ID == 0x0311`。

必须使用 16 位成对比较。任何「读首个字节再取高半字节」的单字节启发式都会
误判：HUSB311 的首字节 `0x00`（`VENDOR_ID` 低字节）为 `0x99`，而
`0x99 & 0xF0 == 0x90`，正落在 FUSB302B 家族 ID 的 `0x9x` 区间。按各自手册的
寄存器定义读取时二者不会冲突。

## Sink 驱动所需的寄存器块

| 功能 | 寄存器 |
| --- | --- |
| 告警 | `0x10 ALERTL`、`0x11 ALERTH`，写 1 清零；`0x12`/`0x13` 为掩码 |
| 角色与 CC | `0x1A ROLE_CONTROL`（b1:0 CC1、b3:2 CC2，取值 01 Rp / **10 Rd** 作 sink；b6 DRP）、`0x19 TCPC_CONTROL`（b0 PLUG_ORIENT，b1 BIST） |
| CC 状态 | `0x1D CC_STATUS`：b5 Look4Connection、b4 Connect_RESULT（0 = 正呈现 Rp，1 = 正呈现 Rd）、b3:2 CC2、b1:0 CC1。**CCx 档位必须按角色解码**：呈现 Rp 时 00 Open / 01 Ra / 10 Rd / 11 保留；呈现 Rd 时 00 Open / 01 Default / 10 1.5 A / 11 3.0 A。`ROLE_CONTROL`（`0x1A`）的 CCx 编码不同：00 保留 / 01 Rp / 10 Rd / 11 Open |
| VBUS 存在 | `0x1E POWER_STATUS`：b3 = 存在检测使能（复位值 1，**不是**存在状态）；b2 = 存在状态（边沿触发比较器，4 V 置位 / 3.8 V 释放）；b6 = `TCPC_INITIAL`（0 = 初始化完成，1 = 仍在初始化） |
| 报文层 | `0x2E MESSAGE_HEADER_INFO`：b2:1 `USBPD_SPECREV`（复位 `01b` = Revision 2.0，`10b` = **Revision 3.0**）；b4 CABLE_PLUG、b3 DATA_ROLE、b0 POWER_ROLE |
| RX 缓冲 | `0x30 RX_BYTE_COUNT`（**从 `0x31` 起算、上限 31、CableReset 时为 `0x01`**，随 `RX_SOP_MSG_STATUS` 告警清除）、`0x31 RX_BUF_FRAME_TYPE`、`0x32`/`0x33` 报文头（字节 0 = bits 7..0）、`0x34`–`0x4F` 七个 32 位数据对象。缓冲可容两组报文 |
| TX 缓冲 | `0x50 TX_BUF_FRAME_TYPE`（b5:4 重试次数 0–3、b2:0 帧类型 `111b` = BIST Carrier Mode 2；**写它触发发送**）、`0x51 TX_BYTE_COUNT`（报文头 + 数据对象，**须与两者一次写入**）、`0x52`/`0x53` 报文头、`0x54`–`0x6F` 七个 32 位数据对象 |
| VCONN | `0x1C POWER_CONTROL`：Rev 2.10 的 b1/b0 标为保留；Rev 2.6 为 `VCONN_POWER_SPT`/`EN_VCONN`。sink 不需要 VCONN 供电 |
| 故障 | `0x1F FAULT_STATUS`：b0 `I2C_ERROR` 有效；b7/b1 在 Rev 2.10 标为保留，Rev 2.6 为 `VCON_OV`/`VCON_OC` |
| 接收使能 | `0x2F RECEIVE_DETECT`（b6..b0 分别使能 Cable Reset / Hard Reset / `SOP_DBG''` / `SOP_DBG'` / `SOP''` / `SOP'` / `SOP`） |
| 命令 | `0x23 COMMAND`：仅接受 0x99 Look4Connection、0xAA RxOneMore、0xDD ResetTransmitBuffer、0xEE ResetReceiverBuffer |

## 能力边界（决定哪些固件假设不成立）

- **无可见的 VBUS 测量寄存器**：手册列有 4–22 V 测量范围，但结果没有寄存器
  可读；电流无测量寄存器。板上只有 4 V / 3.8 V 的 VBUS 存在比较器可用，
  输入侧电压与电流必须由外部器件测量。
- **标准寄存器表里没有复位寄存器，但 vendor 区有**。两份独立实现都在 `0xA0` 写 `1`
  执行软复位（RT1711H 风格），Linux 内核驱动把 `0x80`–`0xFF` 标为 vendor 定义区。
  本手册未记载该寄存器，因此它是实现事实、不是手册事实。软复位后仅 `0x00`–`0x0F`
  保证可读，须等 `POWER_STATUS.TCPC_INITIAL` 清零；常规异常恢复走软复位，不必
  依赖断电重新上电。
- **多处功能位在 Rev 2.10 标 Not Support**：`POWER_CONTROL`（`0x1C`）的放电与电压
  告警控制、`FAULT_STATUS`（`0x1F`）除 b0 `I2C_ERROR` 外的全部故障位、
  `POWER_STATUS`（`0x1E`）的 b0/b4/b5/b7、`POWER_STATUS_MASK`（`0x14`）的 b0/b4/b5，
  以及两个 VBUS 电压告警位。实现不得据此推断可用能力。
- **无 RESET / EN / ADDR 引脚**：QFN-14L 第 8 脚（`NC`）按 Table 2 可悬空或直接接
  GND，本版网表接 GND。
- 数据手册与选型表只标 PD 3.0、最高 100 W（`USBPD_REV = 0x20`，排除 Fast Role
  Swap 与 Unchunked Message）；厂商应用文章标 PD 3.1 与 140 W，见下节。
- 手册未提及 PD 3.1 / EPR / AVS / PPS。这些属于 TCPM 策略，不写在芯片名下。

## 厂商文档中的 PD 3.1 / 140 W 表述

数据手册与选型表只标 PD 3.0，但 Hynetek 官方站点的应用文章自 2021 年起明确
标 **PD 3.1** 与 140 W：

| 来源 | 日期 | 原文 |
| --- | --- | --- |
| <https://www.hynetek.com/2563.html> | 2021-11-19 | “HUSB311 … 符合最新的 USB Type-C 和 USB PD3.1 标准 … **支持 140W（28V/5A）供电和取电**” |
| <https://www.hynetek.com/2589.html> | 2022-04-02 | “基于 HUSB311 的 **140W PD3.1 Sink（诱骗）开发板**”；参考设计档位含 `EPR28V`，支持 AVS `15V~28V` |
| <https://www.hynetek.com/2596.html> | 2022-06-03 | “符合最新的 USB Type-C 和 PD3.1 标准，可以支持 PPS、EPR 等 PD3.1 命令，**支持 140W（28V/5A）供电和取电**” |
| <https://en.hynetek.com/2621.html> | 2023-01-03 | “140W PD3.1 Sink based on HUSB311, which supports 5V, 9V, 12V, 15V, 20V and **EPR28V** … AVS 15V~28V” |
| Hynetek 官方 CSDN 账号 `blog.csdn.net/Hynetek` | 2022-08-12 | 与上表第二行同文的逐字转载 |

原页有 2022 年存档可证非事后改写：
`web.archive.org/web/20221003013042/https://en.hynetek.com/2589.html`。

**反向证据**（同一厂商的产品与手册层）：

- 产品页与选型表标 **PD 3.0 / 最高 100 W**；选型表只把 **HUSB311C** 标为 PD 3.1。
- `EVB_HUSB311_BLA` 用户手册（RD-2206, Rev 1.0）写 “allow up to **100W** of power delivery”。
- 数据手册 Rev 2.6 / Rev 2.10 均标 PD 3.0、100 W，`USBPD_REV = 0x20`。
- 选型表的评估板目录中没有 140 W PD3.1 Sink 评估板（只有 HUSB238 系的 sink EVB）。

**厂商材料自相矛盾**：应用文章标 PD 3.1 / 140 W / 28 V，产品页、选型表、评估板
手册与数据手册标 PD 3.0 / 100 W。本版设计采用应用文章的能力声明，28 V 与
EPR 的实物结果须在 bring-up 中记录；选型与风险见
[ADR 0004](../adr/0004-input-tcpc-selection.md)。

## 电气与引脚

- `VBUS` 绝对最大 **30 V**（−0.3 V 至 30 V）；`CC1`/`CC2` 绝对最大 24 V；
  `VDD`/`VCONN`/`INT_N`/`SCL`/`SDA` 绝对最大 6 V。
- 手册的 Recommended Operating Conditions（Table 3）**只有 VDD 与温度，没有
   VBUS 行**。可用的 VBUS 数字只有 4 V / 3.8 V 比较器阈值、`VBUS_M_RG`
   4–22 V（无寄存器可读）、`vSafe0V` 0.8 V 与 0.5 V / 1 V 测量步进。**功能工作
   范围未发布**；绝对最大 30 V 是压力额定，手册明写其不蕴含功能工作。
- `VDD` 工作 3.0–5.5 V，UVLO 上升 2.7 V、下降 2.64 V。
- QFN-14L 引脚：1/14 `CC2`，2 `VBUS`，3/4 `VDD`，5 `INT_N`（开漏低有效），
  6 `SCL`（50–1000 kHz），7 `SDA`，8 `NC`，9 `GND`，10/11 `CC1`，
  12/13 `VCONN`（Rev 2.6 的推荐工作条件为 3.3–5.5 V、0–600 mA；Rev 2.10 删除
  了这两行）。
- BMC 270–330 kbps；Rd 为 4.6/5.1/5.6 kΩ。VCONN 过流阈值 650 mA 见于 Rev 2.6，
  Rev 2.10 已无此条目。
- 死电池模式下两个 CC 都呈现 Rd，且 `VDD` 有效前寄存器不可访问。

## 手册自身的不一致（实现时不得据此推断）

1. 电气表列出「VBUS Measure Range 4–22 V」，但寄存器表中没有可读取该结果的
   寄存器；`VBUS_MEASURE_ALARM`（`0x25` b2）与 `VBUS_VOL_MONITOR`（`0x1C` b6）
   均标注 Not Supported。
2. `ALERTL` b7 `ALARM_VBUS_VOLTAGE_H` 标注 Not Support。

`0x90` 不属于以上矛盾：`POWER_STATUS[3:2]` 描述的是它的行为，而 Table 7 只覆盖
标准区（`0x00`–`0x6F`）；`0x80`–`0xFF` 是 vendor 区，内核驱动把 `0x90` 命名为
`TCPC_POWER`。本驱动的 VBUS 存在检测依赖该位的复位值 `1`，因此不写它。

## 版本差异

本版网表所引的 Rev. 2.6 与当前 Rev. 2.10 之间累计的修订：修改 `VCONN`
Present 上限、补充 `VCONN` 过流阈值上下限、加入 TID 编号、更新顶标与卷带
信息；Rev. 2.10 删除 `HUSB311_ELA` / `HUSB311_DCC` 两个订购型号。

地址（`HUSB311BLA`/`HUSB311_ACC` = 0x4E）、身份寄存器、`0x2E`/`0x2F` 报文层
字段与 `VBUS` 绝对最大在两版一致。Rev 2.6 另有两个 0x3E 型号（`ELA`/`DCC`）。

`VCONN` 相关条目不一致，Rev 2.6 有、Rev 2.10 标为保留的有：`0x1C` 的
`EN_VCONN`/`VCONN_POWER_SPT`、`0x1F` 的 `VCON_OV`/`VCON_OC`、`0x1B` 的
`DIS_VCON_OV`/`DIS_VCON_OC`、`0x1E` 的 `VCONN_PRESENT`、`0x26` 的
`VCONN_POWER`/`VCONN_OCF`；推荐工作条件中的 VCONN 供电行也被删除。修订历史
只记“修改 VCONN Present 上限”与“补充 VCONN 过流阈值上下限”，并未记录这些位
被移除。

## 引用

- `docs/netlist/tps-husb-checklist.md`
- `docs/mcu-resource-allocation-tps-husb.md`
- `docs/adr/0004-input-tcpc-selection.md`
- `docs/specs/tps-fusb-firmware-hardware-discovery/SPEC.md`
