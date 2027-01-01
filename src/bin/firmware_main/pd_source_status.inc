// Output-PD snapshot for the `tps-husb` Source port.
//
// The Source runtime owns no request channel: it drives U11 and U14 by
// itself. These atomics are the only way an operator can tell a detached port
// from a negotiated contract without a protocol analyzer, so every update
// happens exactly where the runtime makes the corresponding decision.

use core::sync::atomic::{AtomicU16, AtomicU32, AtomicU8};

pub(crate) const SOURCE_STAGE_DETACHED: u8 = 0;
pub(crate) const SOURCE_STAGE_CC_SETTLED: u8 = 1;
pub(crate) const SOURCE_STAGE_VBUS_5V: u8 = 2;
pub(crate) const SOURCE_STAGE_ADVERTISED: u8 = 3;
pub(crate) const SOURCE_STAGE_ACCEPT_SENT: u8 = 4;
pub(crate) const SOURCE_STAGE_POWER_CONFIGURED: u8 = 5;
pub(crate) const SOURCE_STAGE_CONTRACT_READY: u8 = 6;
pub(crate) const SOURCE_STAGE_DISABLED: u8 = 7;

pub(crate) const SOURCE_FAULT_NONE: u8 = 0;
pub(crate) const SOURCE_FAULT_PHY_INIT: u8 = 1;
pub(crate) const SOURCE_FAULT_CC_SETTLE: u8 = 2;
pub(crate) const SOURCE_FAULT_EXTERNAL_VBUS: u8 = 3;
pub(crate) const SOURCE_FAULT_VBUS_INVALID: u8 = 5;
pub(crate) const SOURCE_FAULT_TRANSMIT: u8 = 6;
pub(crate) const SOURCE_FAULT_RECEIVE: u8 = 7;
pub(crate) const SOURCE_FAULT_PS_RDY: u8 = 8;
pub(crate) const SOURCE_FAULT_HARD_RESET: u8 = 9;
pub(crate) const SOURCE_FAULT_DETACH: u8 = 10;
pub(crate) const SOURCE_FAULT_SETPOINT_I2C: u8 = 11;
pub(crate) const SOURCE_FAULT_SETPOINT_RANGE: u8 = 12;
pub(crate) const SOURCE_FAULT_CC_NOT_SINK: u8 = 13;
pub(crate) const SOURCE_FAULT_INPUT_BUDGET: u8 = 14;
pub(crate) const SOURCE_FAULT_PROTOCOL: u8 = 15;

static SOURCE_STAGE: AtomicU8 = AtomicU8::new(SOURCE_STAGE_DETACHED);
static SOURCE_FAULT: AtomicU8 = AtomicU8::new(SOURCE_FAULT_NONE);
static SOURCE_CC: AtomicU8 = AtomicU8::new(0);
static SOURCE_ADVERTISED: AtomicU8 = AtomicU8::new(0);
static SOURCE_CONTRACT_MV: AtomicU16 = AtomicU16::new(0);
static SOURCE_CONTRACT_MA: AtomicU16 = AtomicU16::new(0);
static SOURCE_REQUEST_MV: AtomicU16 = AtomicU16::new(0);
static SOURCE_REQUEST_MA: AtomicU16 = AtomicU16::new(0);
static SOURCE_TX: AtomicU32 = AtomicU32::new(0);
static SOURCE_TX_ERROR: AtomicU8 = AtomicU8::new(0);
static SOURCE_PHY_STATUS: AtomicU32 = AtomicU32::new(0);
static SOURCE_RX: AtomicU32 = AtomicU32::new(0);
static SOURCE_REJECT: AtomicU32 = AtomicU32::new(0);
static SOURCE_RESTARTS: AtomicU32 = AtomicU32::new(0);
static SOURCE_TPS_PROBE_BEFORE: AtomicU8 = AtomicU8::new(0);
static SOURCE_TPS_PROBE_AFTER: AtomicU8 = AtomicU8::new(0);
static SOURCE_RAIL_MV: AtomicU16 = AtomicU16::new(0);
static SOURCE_TPS_MODE: AtomicU8 = AtomicU8::new(0);
static SOURCE_TPS_STATUS: AtomicU8 = AtomicU8::new(0);
static SOURCE_REGS_A: AtomicU32 = AtomicU32::new(0);
static SOURCE_REGS_B: AtomicU32 = AtomicU32::new(0);
static SOURCE_RX_H0: AtomicU32 = AtomicU32::new(0);
static SOURCE_RX_H1: AtomicU32 = AtomicU32::new(0);
static SOURCE_TX_H0: AtomicU32 = AtomicU32::new(0);
static SOURCE_TX_H1: AtomicU32 = AtomicU32::new(0);
static SOURCE_MAX_CURRENT_MA: AtomicU16 = AtomicU16::new(3000);
static SOURCE_INPUT_BUDGET_MW: AtomicU32 = AtomicU32::new(0);
static SOURCE_CABLE_CURRENT_MA: AtomicU16 = AtomicU16::new(0);
static SOURCE_CABLE_PLUGS: AtomicU8 = AtomicU8::new(0);
static SOURCE_CABLE_VDO1: AtomicU32 = AtomicU32::new(0);
static SOURCE_CABLE_VDO2: AtomicU32 = AtomicU32::new(0);
static SOURCE_CABLE_ATTEMPTS: AtomicU32 = AtomicU32::new(0);
static SOURCE_CABLE_RX: AtomicU32 = AtomicU32::new(0);
static SOURCE_CABLE_LAST_HDR: AtomicU32 = AtomicU32::new(0);
static SOURCE_CABLE_VCONN: AtomicU8 = AtomicU8::new(0);
static SOURCE_VBUS_DBG: AtomicU32 = AtomicU32::new(0);
static SOURCE_I2C_ERR: AtomicU8 = AtomicU8::new(0);
static SOURCE_TPS_DIAG: AtomicU32 = AtomicU32::new(0);
static SOURCE_U17_DIAG: AtomicU32 = AtomicU32::new(0);

pub(crate) fn source_stage(stage: u8) {
    SOURCE_STAGE.store(stage, Ordering::Release);
}

pub(crate) fn source_fault(fault: u8) {
    SOURCE_FAULT.store(fault, Ordering::Release);
}

pub(crate) fn source_cc(cc: u8) {
    SOURCE_CC.store(cc, Ordering::Release);
}

pub(crate) fn source_advertised(count: u8) {
    SOURCE_ADVERTISED.store(count, Ordering::Release);
}

pub(crate) fn source_contract(mv: u16, ma: u16) {
    SOURCE_CONTRACT_MV.store(mv, Ordering::Release);
    SOURCE_CONTRACT_MA.store(ma, Ordering::Release);
}

pub(crate) fn source_request(mv: u16, ma: u16) {
    SOURCE_REQUEST_MV.store(mv, Ordering::Release);
    SOURCE_REQUEST_MA.store(ma, Ordering::Release);
}

pub(crate) fn source_tx() {
    SOURCE_TX.fetch_add(1, Ordering::AcqRel);
}
pub(crate) fn source_tx_error(code: u8) {
    SOURCE_TX_ERROR.store(code, Ordering::Release);
}

pub(crate) fn source_phy_status(status0: u8, status1: u8, status0a: u8, status1a: u8) {
    SOURCE_PHY_STATUS.store(u32::from_be_bytes([status0, status1, status0a, status1a]), Ordering::Release);
}

pub(crate) fn source_vbus_dbg(step: u8, above: bool, status0: u8) {
    SOURCE_VBUS_DBG.store(
        ((step as u32) << 24) | ((above as u32) << 16) | status0 as u32,
        Ordering::Release,
    );
}

pub(crate) fn source_i2c_error(code: u8) {
    SOURCE_I2C_ERR.store(code, Ordering::Release);
}

pub(crate) fn source_tps_diag(value: u32) {
    SOURCE_TPS_DIAG.store(value, Ordering::Release);
}

pub(crate) fn source_u17_diag(value: u32) {
    SOURCE_U17_DIAG.store(value, Ordering::Release);
}

/// Record the FUSB302 configuration registers at the point of use:
/// `A = SWITCHES0, SWITCHES1, MEASURE, CONTROL0` and
/// `B = CONTROL1, CONTROL2, CONTROL3, MASKA`.
pub(crate) fn source_regs(a: u32, b: u32) {
    SOURCE_REGS_A.store(a, Ordering::Release);
    SOURCE_REGS_B.store(b, Ordering::Release);
}

pub(crate) fn source_rx() {
    SOURCE_RX.fetch_add(1, Ordering::AcqRel);
}

pub(crate) fn source_rx_header(header: u16) {
    SOURCE_RX_H1.store(SOURCE_RX_H0.load(Ordering::Relaxed), Ordering::Relaxed);
    SOURCE_RX_H0.store(u32::from(header), Ordering::Release);
}

pub(crate) fn source_tx_header(header: u16) {
    SOURCE_TX_H1.store(SOURCE_TX_H0.load(Ordering::Relaxed), Ordering::Relaxed);
    SOURCE_TX_H0.store(u32::from(header), Ordering::Release);
}

pub(crate) fn source_max_current(ma: u16) {
    SOURCE_MAX_CURRENT_MA.store(ma, Ordering::Release);
}

pub(crate) fn source_input_budget_mw(mw: u32) {
    SOURCE_INPUT_BUDGET_MW.store(mw, Ordering::Release);
}

pub(crate) fn source_cable(current_ma: u16, plugs: u8, vdo1: u32, vdo2: u32) {
    SOURCE_CABLE_CURRENT_MA.store(current_ma, Ordering::Release);
    SOURCE_CABLE_PLUGS.store(plugs, Ordering::Release);
    SOURCE_CABLE_VDO1.store(vdo1, Ordering::Release);
    SOURCE_CABLE_VDO2.store(vdo2, Ordering::Release);
}

pub(crate) fn source_cable_attempt() {
    SOURCE_CABLE_ATTEMPTS.fetch_add(1, Ordering::AcqRel);
}

pub(crate) fn source_cable_rx(header: u16) {
    SOURCE_CABLE_RX.fetch_add(1, Ordering::AcqRel);
    SOURCE_CABLE_LAST_HDR.store(u32::from(header), Ordering::Release);
}

pub(crate) fn source_cable_vconn(ok: bool) {
    SOURCE_CABLE_VCONN.store(u8::from(ok), Ordering::Release);
}

pub(crate) fn source_reject() {
    SOURCE_REJECT.fetch_add(1, Ordering::AcqRel);
}

pub(crate) fn source_restart() {
    SOURCE_RESTARTS.fetch_add(1, Ordering::AcqRel);
}

/// Record the U14 identity read taken with CE_TPS still asserted and after it
/// is released: a chip that answers neither time is absent or unpowered, which
/// is a different repair than a chip that answers late.
pub(crate) fn source_tps_probe(before: u8, after: u8) {
    SOURCE_TPS_PROBE_BEFORE.store(before, Ordering::Release);
    SOURCE_TPS_PROBE_AFTER.store(after, Ordering::Release);
}

/// Record the output-voltage confirmation from U17 INA226 on VOUT_TPS.
/// TPS55288 MODE/STATUS and the FUSB302 external-VBUS comparator remain
/// diagnostics; contract voltage gating uses U17.
pub(crate) fn source_rail_mv(millivolts: u16) {
    SOURCE_RAIL_MV.store(millivolts, Ordering::Release);
}

pub(crate) fn source_rail(millivolts: u16, mode: u8, status: u8) {
    SOURCE_RAIL_MV.store(millivolts, Ordering::Release);
    SOURCE_TPS_MODE.store(mode, Ordering::Release);
    SOURCE_TPS_STATUS.store(status, Ordering::Release);
}

/// Clear every per-attach field when a new session starts, the port detaches,
/// or a Hard Reset recovery completes. Cumulative counters (`tx`, `rx`,
/// `reject`, `restarts`) are intentionally preserved.
pub(crate) fn source_session_reset() {
    SOURCE_STAGE.store(SOURCE_STAGE_DETACHED, Ordering::Release);
    SOURCE_FAULT.store(SOURCE_FAULT_NONE, Ordering::Release);
    SOURCE_CONTRACT_MV.store(0, Ordering::Release);
    SOURCE_CONTRACT_MA.store(0, Ordering::Release);
    SOURCE_REQUEST_MV.store(0, Ordering::Release);
    SOURCE_REQUEST_MA.store(0, Ordering::Release);
    SOURCE_ADVERTISED.store(0, Ordering::Release);
    SOURCE_CC.store(0, Ordering::Release);
    SOURCE_TX_ERROR.store(0, Ordering::Release);
    SOURCE_PHY_STATUS.store(0, Ordering::Release);
    SOURCE_VBUS_DBG.store(0, Ordering::Release);
    SOURCE_I2C_ERR.store(0, Ordering::Release);
    SOURCE_TPS_DIAG.store(0, Ordering::Release);
    SOURCE_U17_DIAG.store(0, Ordering::Release);
    SOURCE_RAIL_MV.store(0, Ordering::Release);
    SOURCE_TPS_MODE.store(0, Ordering::Release);
    SOURCE_TPS_STATUS.store(0, Ordering::Release);
    SOURCE_TPS_PROBE_BEFORE.store(0, Ordering::Release);
    SOURCE_TPS_PROBE_AFTER.store(0, Ordering::Release);
    SOURCE_MAX_CURRENT_MA.store(3000, Ordering::Release);
    SOURCE_INPUT_BUDGET_MW.store(0, Ordering::Release);
    SOURCE_CABLE_CURRENT_MA.store(0, Ordering::Release);
    SOURCE_CABLE_PLUGS.store(0, Ordering::Release);
    SOURCE_CABLE_VDO1.store(0, Ordering::Release);
    SOURCE_CABLE_VDO2.store(0, Ordering::Release);
    SOURCE_CABLE_ATTEMPTS.store(0, Ordering::Release);
    SOURCE_CABLE_RX.store(0, Ordering::Release);
    SOURCE_CABLE_LAST_HDR.store(0, Ordering::Release);
    SOURCE_CABLE_VCONN.store(0, Ordering::Release);
}

const fn source_stage_name(stage: u8) -> &'static str {
    match stage {
        SOURCE_STAGE_CC_SETTLED => "cc_settled",
        SOURCE_STAGE_VBUS_5V => "vbus_5v",
        SOURCE_STAGE_ADVERTISED => "advertised",
        SOURCE_STAGE_ACCEPT_SENT => "accept_sent",
        SOURCE_STAGE_POWER_CONFIGURED => "power_configured",
        SOURCE_STAGE_CONTRACT_READY => "contract_ready",
        SOURCE_STAGE_DISABLED => "disabled",
        _ => "detached",
    }
}

const fn source_probe_name(code: u8) -> &'static str {
    match code {
        1 => "ok",
        2 => "nack",
        3 => "bus",
        4 => "other",
        _ => "unprobed",
    }
}

const fn source_fault_name(fault: u8) -> &'static str {
    match fault {
        SOURCE_FAULT_PHY_INIT => "phy_init",
        SOURCE_FAULT_CC_SETTLE => "cc_settle",
        SOURCE_FAULT_EXTERNAL_VBUS => "external_vbus",
        SOURCE_FAULT_VBUS_INVALID => "vbus_invalid",
        SOURCE_FAULT_TRANSMIT => "transmit",
        SOURCE_FAULT_RECEIVE => "receive",
        SOURCE_FAULT_PS_RDY => "ps_rdy",
        SOURCE_FAULT_HARD_RESET => "hard_reset",
        SOURCE_FAULT_DETACH => "detach",
        SOURCE_FAULT_SETPOINT_I2C => "setpoint_i2c",
        SOURCE_FAULT_SETPOINT_RANGE => "setpoint_range",
        SOURCE_FAULT_CC_NOT_SINK => "cc_not_sink",
        SOURCE_FAULT_INPUT_BUDGET => "input_budget",
        SOURCE_FAULT_PROTOCOL => "protocol",
        _ => "none",
    }
}


/// Write the output-PD snapshot as one JSON object.
///
/// The advertised PDO list is derived from the discovered cable current and
/// the conservative input-power budget so it always matches the
/// Source_Capabilities sent on the wire.
pub(crate) fn write_source_pd_json<W: core::fmt::Write>(out: &mut W) -> core::fmt::Result {
    use isolapurr_firmware_core::pd_source::FixedPdoSet;
    let stage = SOURCE_STAGE.load(Ordering::Acquire);
    let fault = SOURCE_FAULT.load(Ordering::Acquire);
    write!(
        out,
        "{{\"stage\":\"{}\",\"stageCode\":{},\"fault\":\"{}\",\"faultCode\":{},\"cc\":{},\"advertised\":{},\"maxCurrentMa\":{},\"inputBudgetMw\":{},\"cableCurrentMa\":{},\"cablePlugs\":{},\"cableVdo1\":\"0x{:08x}\",\"cableVdo2\":\"0x{:08x}\",\"cableAttempts\":{},\"cableRx\":{},\"cableLastHdr\":\"0x{:04x}\",\"vconnOk\":{},\"contractMv\":{},\"contractMa\":{},\"requestMv\":{},\"requestMa\":{},\"tx\":{},\"txError\":{},\"i2cErr\":{},\"phyStatus\":\"0x{:08x}\",\"vbusDbg\":\"0x{:08x}\",\"regsA\":\"0x{:08x}\",\"regsB\":\"0x{:08x}\",\"rx\":{},\"rxH0\":\"0x{:04x}\",\"rxH1\":\"0x{:04x}\",\"txH0\":\"0x{:04x}\",\"txH1\":\"0x{:04x}\",\"reject\":{},\"restarts\":{},\"tpsBefore\":\"{}\",\"tpsAfter\":\"{}\",\"railMv\":{},\"tpsMode\":{},\"tpsStatus\":{},\"tpsDiag\":\"0x{:08x}\",\"u17Diag\":\"0x{:08x}\",\"pdos\":[",
        source_stage_name(stage),
        stage,
        source_fault_name(fault),
        fault,
        SOURCE_CC.load(Ordering::Acquire),
        SOURCE_ADVERTISED.load(Ordering::Acquire),
        SOURCE_MAX_CURRENT_MA.load(Ordering::Acquire),
        SOURCE_INPUT_BUDGET_MW.load(Ordering::Acquire),
        SOURCE_CABLE_CURRENT_MA.load(Ordering::Acquire),
        SOURCE_CABLE_PLUGS.load(Ordering::Acquire),
        SOURCE_CABLE_VDO1.load(Ordering::Acquire),
        SOURCE_CABLE_VDO2.load(Ordering::Acquire),
        SOURCE_CABLE_ATTEMPTS.load(Ordering::Acquire),
        SOURCE_CABLE_RX.load(Ordering::Acquire),
        SOURCE_CABLE_LAST_HDR.load(Ordering::Acquire),
        SOURCE_CABLE_VCONN.load(Ordering::Acquire),
        SOURCE_CONTRACT_MV.load(Ordering::Acquire),
        SOURCE_CONTRACT_MA.load(Ordering::Acquire),
        SOURCE_REQUEST_MV.load(Ordering::Acquire),
        SOURCE_REQUEST_MA.load(Ordering::Acquire),
        SOURCE_TX.load(Ordering::Acquire),
        SOURCE_TX_ERROR.load(Ordering::Acquire),
        SOURCE_I2C_ERR.load(Ordering::Acquire),
        SOURCE_PHY_STATUS.load(Ordering::Acquire),
        SOURCE_VBUS_DBG.load(Ordering::Acquire),
        SOURCE_REGS_A.load(Ordering::Acquire),
        SOURCE_REGS_B.load(Ordering::Acquire),
        SOURCE_RX.load(Ordering::Acquire),
        SOURCE_RX_H0.load(Ordering::Acquire),
        SOURCE_RX_H1.load(Ordering::Acquire),
        SOURCE_TX_H0.load(Ordering::Acquire),
        SOURCE_TX_H1.load(Ordering::Acquire),
        SOURCE_REJECT.load(Ordering::Acquire),
        SOURCE_RESTARTS.load(Ordering::Acquire),
        source_probe_name(SOURCE_TPS_PROBE_BEFORE.load(Ordering::Acquire)),
        source_probe_name(SOURCE_TPS_PROBE_AFTER.load(Ordering::Acquire)),
        SOURCE_RAIL_MV.load(Ordering::Acquire),
        SOURCE_TPS_MODE.load(Ordering::Acquire),
        SOURCE_TPS_STATUS.load(Ordering::Acquire),
        SOURCE_TPS_DIAG.load(Ordering::Acquire),
        SOURCE_U17_DIAG.load(Ordering::Acquire),
    )?;
    let pdos = FixedPdoSet::for_power_budget_mw(
        SOURCE_MAX_CURRENT_MA.load(Ordering::Acquire),
        SOURCE_INPUT_BUDGET_MW.load(Ordering::Acquire),
    );
    for (index, pdo) in pdos.entries().iter().enumerate() {
        if index > 0 {
            out.write_str(",")?;
        }
        write!(
            out,
            "{{\"position\":{},\"voltageMv\":{},\"maxCurrentMa\":{}}}",
            index + 1,
            pdo.voltage_mv,
            pdo.max_current_ma
        )?;
    }
    out.write_str("]}")
}
