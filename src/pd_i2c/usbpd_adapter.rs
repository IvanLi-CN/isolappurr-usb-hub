use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, Ordering};

use defmt::info;
use embassy_time::{Duration, Instant, Timer};
use esp_hal::gpio::Output;
use fusb302::{CcPin, Fusb302, PdPacket, SopType};
use isolapurr_firmware_core::tps_fusb_power::{InputEvent, InputPowerSelector};
use uom::si::electric_current::milliampere;
use uom::si::electric_potential::millivolt;
use usbpd::protocol_layer::message::data::request::{CurrentRequest, PowerSource, VoltageRequest};
use usbpd::protocol_layer::message::data::source_capabilities::{
    Augmented, PowerDataObject, SourceCapabilities,
};
use usbpd::sink::device_policy_manager::DevicePolicyManager;
use usbpd::timers::Timer as UsbPdTimer;
use usbpd_traits::{Driver, DriverRxError, DriverTxError};

/// Lower bound for a host-specified input PD voltage, in millivolts.
///
/// The board's USB input is rated 5-28 V. Below 5 V the S3 cannot hold VSYS up:
/// requesting PPS 3.3 V was measured to brown the device out until the source
/// withdrew the contract. Reject such targets before changing any state.
pub const MIN_INPUT_PD_VOLTAGE_MV: u32 = 5_000;

/// U10 sink status visible to diagnostics without exposing its controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SinkStatus {
    /// No VBUS has been observed.
    Detached = 0,
    /// VBUS is present but the source has not advertised a usable 9 V PDO.
    SourceUnsupported = 1,
    /// A fixed 9 V / 1 A request has been sent.
    Requesting9V1A = 2,
    /// PS_RDY was received and the VBUS comparator confirmed the 9 V range.
    Contract9V1A = 3,
    /// A policy, measurement, or bus fault forced the input path off.
    Fault = 4,
    /// A 9 V / 1 A request against a PPS APDO has been sent.
    Requesting9VPps1A = 5,
    /// PS_RDY was received for the PPS 9 V contract.
    Contract9VPps1A = 6,
}

impl SinkStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Detached => "detached",
            Self::SourceUnsupported => "source_unsupported",
            Self::Requesting9V1A => "requesting_9v_1a",
            Self::Contract9V1A => "contract_9v_1a",
            Self::Fault => "fault",
            Self::Requesting9VPps1A => "requesting_9v_pps_1a",
            Self::Contract9VPps1A => "contract_9v_pps_1a",
        }
    }
}

static SINK_STATUS: AtomicU8 = AtomicU8::new(SinkStatus::Detached as u8);
static SINK_VBUS_NINE_VOLTS: AtomicU8 = AtomicU8::new(0);

/// Whether the board can measure its own input voltage.
///
/// `tps-fusb` puts an INA226-derived comparator in front of the input path and
/// confirms the rail before closing it. `tps-husb` has no input measurement at
/// all, so the accepted PD contract is the only evidence available.
#[cfg(feature = "board_tps_husb")]
const INPUT_VOLTAGE_MEASURABLE: bool = false;
#[cfg(not(feature = "board_tps_husb"))]
const INPUT_VOLTAGE_MEASURABLE: bool = true;

/// Whether the second input pin is a selector this DPM drives.
///
/// `tps-fusb` uses GPIO35 as `VIN_SEL`; `tps-husb` uses it as `DC_CE`, which
/// must stay low so the DC path keeps working.
/// Whether the DPM closes the USB input path once the contract is accepted.
///
/// Kept separate so the contract can be observed without the parallel-input
/// path, which is what a first bring-up needs.
const USB_INPUT_PATH_ENABLED: bool = false;

/// Whether a PPS APDO may be requested instead of a fixed 9 V PDO.
const PPS_REQUEST_ENABLED: bool = true;

#[cfg(feature = "board_tps_husb")]
const INPUT_SELECT_OWNED_BY_HUS: bool = true;
#[cfg(not(feature = "board_tps_husb"))]
const INPUT_SELECT_OWNED_BY_HUS: bool = false;

/// Where the HUSB311 sink path stopped, so a serial-only session can tell
/// "no VBUS" from "VBUS seen but no Source_Capabilities".
static PD_STAGE: AtomicU8 = AtomicU8::new(0);
static PD_CC_BITS: AtomicU8 = AtomicU8::new(0);
static PD_POWER_BITS: AtomicU8 = AtomicU8::new(0);
static PD_ALERT_BITS: AtomicU16 = AtomicU16::new(0);
static PD_SOFT_RESET: AtomicU8 = AtomicU8::new(0);
static PD_RX_POLLS: AtomicU32 = AtomicU32::new(0);
static PD_RX_COUNT: AtomicU8 = AtomicU8::new(0);
static PD_ROLE_CTRL: AtomicU8 = AtomicU8::new(0);
static PD_RX_DETECT: AtomicU8 = AtomicU8::new(0);
static PD_ORIENTATION: AtomicU8 = AtomicU8::new(0);
static PD_DRAINED: AtomicU8 = AtomicU8::new(0);
static PD_HEARTBEAT: AtomicU32 = AtomicU32::new(0);
static PD_RX_BUS_ERRORS: AtomicU32 = AtomicU32::new(0);
static PD_RX_PROTOCOL_ERRORS: AtomicU32 = AtomicU32::new(0);
static PD_TOTAL_PDOS: AtomicU8 = AtomicU8::new(0);
static PD_FIXED_PDOS: AtomicU8 = AtomicU8::new(0);
static PD_PPS_PDOS: AtomicU8 = AtomicU8::new(0);
static PD_MAX_FIXED_MV: AtomicU16 = AtomicU16::new(0);
static PD_MAX_PPS_MV: AtomicU16 = AtomicU16::new(0);
static PD_REQUEST_COUNT: AtomicU32 = AtomicU32::new(0);
static PD_KEEPALIVE: AtomicU32 = AtomicU32::new(0);
static PD_GET_EVENT: AtomicU32 = AtomicU32::new(0);

/// Host-specified input target, packed into one atomic so the PD task and the
/// JSONL handlers can exchange it without a lock.
///
/// Layout: bit 31 = manual mode, bits 30..16 = voltage in 10 mV units
/// (0..=32767 -> 0..=327.67 V, well past any PD range), bits 15..4 = current in
/// mA (0 means "use the PDO maximum"), bits 3..1 unused, bit 0 = protocol
/// (0 fixed, 1 pps). A zero word means automatic mode.
static PD_TARGET: AtomicU32 = AtomicU32::new(0);
/// Number of refresh attempts the source rejected while a manual target was set.
static PD_REFRESH_FAILURES: AtomicU32 = AtomicU32::new(0);
/// Set by `input.pd_reset`; the policy engine consumes it by re-running
/// capability selection without changing the stored target.
static PD_RESET_REQUESTED: AtomicBool = AtomicBool::new(false);
/// The contract the engine last asked the source for, packed the same way as
/// `PD_TARGET` minus the manual flag. Zero means nothing was requested yet.
/// This is the only truthful voltage report on a board with no input sensing:
/// the source may ignore the request, so readers compare it against the
/// supply's own display.
static PD_CONTRACT: AtomicU32 = AtomicU32::new(0);

/// Decoded source capabilities, published by `request()` so the JSONL surface
/// can report what the source actually offers. Each entry packs
/// `kind(2) | max_ma(16) | lo_mv(12)` for fixed PDOs (`lo_mv` is the voltage)
/// and `kind(2) | max_ma(16) | hi_mv(12)` for APDOs (`lo` in the companion
/// array). Eight entries cover every PD 3.0 source in practice.
static PD_PDO_COUNT: AtomicU8 = AtomicU8::new(0);
static PD_PDO_KIND: [AtomicU8; 8] = [const { AtomicU8::new(0) }; 8];
static PD_PDO_MAX_MA: [AtomicU16; 8] = [const { AtomicU16::new(0) }; 8];
static PD_PDO_LO_MV: [AtomicU16; 8] = [const { AtomicU16::new(0) }; 8];
static PD_PDO_HI_MV: [AtomicU16; 8] = [const { AtomicU16::new(0) }; 8];

pub fn pd_stage() -> &'static str {
    match PD_STAGE.load(Ordering::Acquire) {
        1 => "init_ok",
        2 => "role_ok",
        3 => "receive_ok",
        4 => "policy_running",
        5 => "vbus_seen",
        6 => "source_caps_seen",
        7 => "request_sent",
        8 => "contract",
        9 => "task_entry",
        11 => "init_failed",
        12 => "role_failed",
        13 => "receive_failed",
        14 => "rx_packet",
        15 => "soft_reset_sent",
        21 => "rx_error",
        30 => "policy_stopped",
        32 => "policy_unresponsive",
        33 => "policy_protocol",
        31 => "policy_returned",
        _ => "task_not_started",
    }
}

pub fn pd_cc_bits() -> u8 {
    PD_CC_BITS.load(Ordering::Acquire)
}

pub fn pd_power_bits() -> u8 {
    PD_POWER_BITS.load(Ordering::Acquire)
}

pub fn pd_alert_bits() -> u16 {
    PD_ALERT_BITS.load(Ordering::Acquire)
}

pub fn pd_soft_reset() -> &'static str {
    match PD_SOFT_RESET.load(Ordering::Acquire) {
        1 => "queued",
        2 => "tx_success",
        3 => "tx_failed",
        4 => "tx_discarded",
        5 => "tx_other",
        6 => "write_error",
        _ => "not_tried",
    }
}

pub fn set_pd_soft_reset(value: u8) {
    PD_SOFT_RESET.store(value, Ordering::Release);
}

pub fn pd_keepalive_count() -> u32 {
    PD_KEEPALIVE.load(Ordering::Acquire)
}

pub fn pd_get_event_count() -> u32 {
    PD_GET_EVENT.load(Ordering::Acquire)
}

pub fn pd_rx_polls() -> u32 {
    PD_RX_POLLS.load(Ordering::Relaxed)
}

/// Protocol of the host-specified input target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputPdProtocol {
    Fixed,
    Pps,
}

impl InputPdProtocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Pps => "pps",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "fixed" => Some(Self::Fixed),
            "pps" => Some(Self::Pps),
            _ => None,
        }
    }

    fn bit(self) -> u32 {
        match self {
            Self::Fixed => 0,
            Self::Pps => 1,
        }
    }
}

/// A host-specified input PD request. `current_ma == 0` means "use the maximum
/// the matched PDO advertises".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputPdTarget {
    pub protocol: InputPdProtocol,
    pub voltage_mv: u32,
    pub current_ma: u32,
}

impl InputPdTarget {
    fn encode(self) -> u32 {
        (1 << 31) | self.encode_raw()
    }

    fn encode_raw(self) -> u32 {
        let v = (self.voltage_mv / 10).min(0x7FFF);
        let i = self.current_ma.min(0x7FFF);
        (v << 16) | (i << 1) | self.protocol.bit()
    }

    fn decode(word: u32) -> Option<Self> {
        if word & (1 << 31) == 0 {
            return None;
        }
        Self::decode_raw(word)
    }

    fn decode_raw(word: u32) -> Option<Self> {
        if word == 0 {
            return None;
        }
        let protocol = if word & 1 == 1 {
            InputPdProtocol::Pps
        } else {
            InputPdProtocol::Fixed
        };
        Some(Self {
            protocol,
            voltage_mv: ((word >> 16) & 0x7FFF) * 10,
            current_ma: (word >> 1) & 0x7FFF,
        })
    }
}

/// The host-specified target, or `None` while the device runs its default
/// policy.
pub fn input_pd_target() -> Option<InputPdTarget> {
    InputPdTarget::decode(PD_TARGET.load(Ordering::Acquire))
}

pub fn set_input_pd_target(target: Option<InputPdTarget>) {
    PD_TARGET.store(target.map_or(0, InputPdTarget::encode), Ordering::Release);
}

/// The contract the engine last requested, or `None` before the first request.
pub fn input_pd_contract() -> Option<InputPdTarget> {
    InputPdTarget::decode_raw(PD_CONTRACT.load(Ordering::Acquire))
}

fn set_input_pd_contract(target: Option<InputPdTarget>) {
    PD_CONTRACT.store(
        target.map_or(0, InputPdTarget::encode_raw),
        Ordering::Release,
    );
}

pub fn pd_refresh_failures() -> u32 {
    PD_REFRESH_FAILURES.load(Ordering::Relaxed)
}

pub fn bump_pd_refresh_failures() {
    PD_REFRESH_FAILURES.fetch_add(1, Ordering::Relaxed);
}

/// Ask the policy engine to re-run capability selection for the current
/// target without changing it.
pub fn request_input_pd_renegotiation() {
    PD_RESET_REQUESTED.store(true, Ordering::Release);
}

fn take_renegotiation_request() -> bool {
    PD_RESET_REQUESTED.swap(false, Ordering::AcqRel)
}

/// One decoded source capability, as reported by `input.pd_get`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourcePdo {
    pub is_pps: bool,
    /// Voltage for a fixed PDO; lower bound of the programmable range for a PPS PDO.
    pub lo_mv: u32,
    /// Upper bound of the programmable range; equals `lo_mv` for a fixed PDO.
    pub hi_mv: u32,
    pub max_ma: u32,
}

/// Publish the decoded source capabilities for the JSONL surface.
pub fn set_source_pdos(pdos: &[SourcePdo]) {
    let count = pdos.len().min(8);
    for (index, pdo) in pdos.iter().take(count).enumerate() {
        PD_PDO_KIND[index].store(u8::from(pdo.is_pps), Ordering::Release);
        PD_PDO_MAX_MA[index].store(pdo.max_ma.min(u16::MAX as u32) as u16, Ordering::Release);
        PD_PDO_LO_MV[index].store(pdo.lo_mv.min(u16::MAX as u32) as u16, Ordering::Release);
        PD_PDO_HI_MV[index].store(pdo.hi_mv.min(u16::MAX as u32) as u16, Ordering::Release);
    }
    PD_PDO_COUNT.store(count as u8, Ordering::Release);
}

pub fn source_pdos() -> ([SourcePdo; 8], usize) {
    let mut entries = [SourcePdo {
        is_pps: false,
        lo_mv: 0,
        hi_mv: 0,
        max_ma: 0,
    }; 8];
    let count = usize::from(PD_PDO_COUNT.load(Ordering::Acquire)).min(8);
    for (index, entry) in entries.iter_mut().take(count).enumerate() {
        let lo = u32::from(PD_PDO_LO_MV[index].load(Ordering::Acquire));
        let hi = u32::from(PD_PDO_HI_MV[index].load(Ordering::Acquire));
        *entry = SourcePdo {
            is_pps: PD_PDO_KIND[index].load(Ordering::Acquire) != 0,
            lo_mv: lo,
            hi_mv: if hi == 0 { lo } else { hi },
            max_ma: u32::from(PD_PDO_MAX_MA[index].load(Ordering::Acquire)),
        };
    }
    (entries, count)
}

pub fn pd_rx_count() -> u8 {
    PD_RX_COUNT.load(Ordering::Acquire)
}

/// Decode the source's PDO list into the compact form `input.pd_get` reports.
/// Resolve `current_ma == 0` ("use the PDO's maximum") to the actual current
/// the matched source PDO advertises, so the reported contract carries a number
/// rather than a sentinel.
fn resolve_target_current(target: InputPdTarget, source_capabilities: &SourceCapabilities) -> u32 {
    if target.current_ma != 0 {
        return target.current_ma;
    }
    for pdo in source_capabilities.pdos() {
        match (target.protocol, pdo) {
            (InputPdProtocol::Fixed, PowerDataObject::FixedSupply(supply))
                if supply.voltage().get::<millivolt>() as u32 == target.voltage_mv =>
            {
                return supply.max_current().get::<milliampere>() as u32;
            }
            (InputPdProtocol::Pps, PowerDataObject::Augmented(Augmented::Spr(spr)))
                if spr.min_voltage().get::<millivolt>() as u32 <= target.voltage_mv
                    && spr.max_voltage().get::<millivolt>() as u32 >= target.voltage_mv =>
            {
                return spr.max_current().get::<milliampere>() as u32;
            }
            _ => {}
        }
    }
    target.current_ma
}

fn publish_source_pdos(source_capabilities: &SourceCapabilities) {
    let mut entries = [SourcePdo {
        is_pps: false,
        lo_mv: 0,
        hi_mv: 0,
        max_ma: 0,
    }; 8];
    let mut count = 0usize;
    for pdo in source_capabilities.pdos() {
        if count == entries.len() {
            break;
        }
        match pdo {
            PowerDataObject::FixedSupply(supply) => {
                let mv = supply.voltage().get::<millivolt>() as u32;
                entries[count] = SourcePdo {
                    is_pps: false,
                    lo_mv: mv,
                    hi_mv: mv,
                    max_ma: supply.max_current().get::<milliampere>() as u32,
                };
                count += 1;
            }
            PowerDataObject::Augmented(Augmented::Spr(spr)) => {
                entries[count] = SourcePdo {
                    is_pps: true,
                    lo_mv: spr.min_voltage().get::<millivolt>() as u32,
                    hi_mv: spr.max_voltage().get::<millivolt>() as u32,
                    max_ma: spr.max_current().get::<milliampere>() as u32,
                };
                count += 1;
            }
            _ => {}
        }
    }
    set_source_pdos(&entries[..count]);
}

pub fn pd_role_control() -> u8 {
    PD_ROLE_CTRL.load(Ordering::Acquire)
}

pub fn pd_rx_detect() -> u8 {
    PD_RX_DETECT.load(Ordering::Acquire)
}

pub fn set_pd_config(role: u8, rx_detect: u8) {
    PD_ROLE_CTRL.store(role, Ordering::Release);
    PD_RX_DETECT.store(rx_detect, Ordering::Release);
}

pub fn pd_orientation() -> u8 {
    PD_ORIENTATION.load(Ordering::Acquire)
}

pub fn set_pd_orientation(value: u8) {
    PD_ORIENTATION.store(value, Ordering::Release);
}

pub fn set_pd_pdo_counts(total: u8, fixed: u8, pps: u8, max_fixed_mv: u16, max_pps_mv: u16) {
    PD_TOTAL_PDOS.store(total, Ordering::Release);
    PD_FIXED_PDOS.store(fixed, Ordering::Release);
    PD_PPS_PDOS.store(pps, Ordering::Release);
    PD_MAX_FIXED_MV.store(max_fixed_mv, Ordering::Release);
    PD_MAX_PPS_MV.store(max_pps_mv, Ordering::Release);
}

pub fn pd_request_count() -> u32 {
    PD_REQUEST_COUNT.load(Ordering::Acquire)
}

pub fn pd_pdo_counts() -> (u8, u8, u8, u16, u16) {
    (
        PD_TOTAL_PDOS.load(Ordering::Acquire),
        PD_FIXED_PDOS.load(Ordering::Acquire),
        PD_PPS_PDOS.load(Ordering::Acquire),
        PD_MAX_FIXED_MV.load(Ordering::Acquire),
        PD_MAX_PPS_MV.load(Ordering::Acquire),
    )
}

pub fn pd_rx_bus_errors() -> u32 {
    PD_RX_BUS_ERRORS.load(Ordering::Acquire)
}

pub fn pd_rx_protocol_errors() -> u32 {
    PD_RX_PROTOCOL_ERRORS.load(Ordering::Acquire)
}

pub fn bump_pd_heartbeat() {
    PD_HEARTBEAT.fetch_add(1, Ordering::Relaxed);
}

pub fn pd_heartbeat() -> u32 {
    PD_HEARTBEAT.load(Ordering::Acquire)
}

pub fn pd_drained() -> u8 {
    PD_DRAINED.load(Ordering::Acquire)
}

pub fn set_pd_drained(value: usize) {
    PD_DRAINED.store(value.min(255) as u8, Ordering::Release);
}

pub fn set_pd_stage(stage: u8) {
    PD_STAGE.store(stage, Ordering::Release);
}

pub fn sink_status() -> SinkStatus {
    match SINK_STATUS.load(Ordering::Acquire) {
        1 => SinkStatus::SourceUnsupported,
        2 => SinkStatus::Requesting9V1A,
        3 => SinkStatus::Contract9V1A,
        4 => SinkStatus::Fault,
        5 => SinkStatus::Requesting9VPps1A,
        6 => SinkStatus::Contract9VPps1A,
        _ => SinkStatus::Detached,
    }
}

fn set_sink_status(status: SinkStatus) {
    SINK_STATUS.store(status as u8, Ordering::Release);
}

pub struct EmbassyUsbPdTimer;

impl UsbPdTimer for EmbassyUsbPdTimer {
    async fn after_millis(milliseconds: u64) {
        Timer::after_millis(milliseconds).await;
    }
}

/// Which 9 V contract the policy engine asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NineVoltKind {
    /// No 9 V PDO was usable, so the engine fell back to vSafe5V.
    None,
    /// A fixed 9 V PDO.
    Fixed,
    /// A Programmable Power Supply APDO tuned to 9 V.
    Pps,
}

/// DPM for the 9 V / 1 A input contract.
///
/// A PPS APDO is preferred when the source advertises one that covers 9 V,
/// because it lets the contract track the rail instead of landing on a coarse
/// fixed step. A fixed 9 V PDO is the fallback. The DPM owns the input path
/// pins only after the policy engine has received PS_RDY, and it never enables
/// a path for the 5 V fallback request.
pub struct FixedNineVoltSinkDpm<'d> {
    vin_en: Output<'d>,
    vin_sel: Output<'d>,
    selector: InputPowerSelector,
    requested: NineVoltKind,
    /// PPS keep-alive needs a *different* voltage on each periodic Request, so
    /// the source re-drives its output. Without the nudge the source treats the
    /// repeat as a no-op and hard-resets the contract.
    pps_trim_mv: u16,
    /// Source the current PPS contract was built on; the keep-alive re-requests
    /// against the same object position.
    last_pps_source: Option<usbpd::protocol_layer::message::data::request::Pps>,
    /// When the last keep-alive Request was issued.
    pps_refresh_at: Option<Instant>,
}

impl<'d> FixedNineVoltSinkDpm<'d> {
    pub fn new(vin_en: Output<'d>, vin_sel: Output<'d>) -> Self {
        Self {
            vin_en,
            vin_sel,
            selector: InputPowerSelector::new(),
            requested: NineVoltKind::None,
            pps_trim_mv: 0,
            last_pps_source: None,
            pps_refresh_at: None,
        }
    }

    fn disable_input(&mut self) {
        self.vin_en.set_low();
        self.selector.handle(InputEvent::Fault);
    }

    async fn enable_usb_input(&mut self, contract_ok: bool, kind: NineVoltKind) {
        self.vin_en.set_low();
        Timer::after_millis(5).await;
        // `VIN_SEL` only exists on `tps-fusb`, where it routes the shared input
        // sense. On `tps-husb` the same pin is `DC_CE`, where a high level
        // *disables* the DC path, so driving it here would cut the very supply
        // that runs the MCU.
        if !INPUT_SELECT_OWNED_BY_HUS {
            self.vin_sel.set_high();
        }
        if contract_ok {
            self.vin_en.set_high();
            let _ = self.selector.handle(InputEvent::UsbContract9V1A);
            set_pd_stage(8);
            set_sink_status(match kind {
                NineVoltKind::Pps => SinkStatus::Contract9VPps1A,
                _ => SinkStatus::Contract9V1A,
            });
        } else {
            self.disable_input();
            set_sink_status(SinkStatus::Fault);
        }
    }
}

impl DevicePolicyManager for FixedNineVoltSinkDpm<'_> {
    async fn inform(&mut self, source_capabilities: &SourceCapabilities) {
        set_pd_stage(6);
        // Record the shape of the advertisement: total PDOs, how many are
        // fixed or PPS, and the highest voltage each family offers. That is
        // enough to see why a 9 V request cannot be built.
        let mut total = 0u8;
        let mut fixed = 0u8;
        let mut pps = 0u8;
        let mut max_fixed_mv = 0u16;
        let mut max_pps_mv = 0u16;
        for pdo in source_capabilities.pdos().iter() {
            total += 1;
            if let PowerDataObject::FixedSupply(f) = pdo {
                fixed += 1;
                let mv = (f.voltage().get::<millivolt>() as u16).min(65_535);
                max_fixed_mv = max_fixed_mv.max(mv);
            }
            if let PowerDataObject::Augmented(Augmented::Spr(p)) = pdo {
                pps += 1;
                let mv = (p.max_voltage().get::<millivolt>() as u16).min(65_535);
                max_pps_mv = max_pps_mv.max(mv);
            }
        }
        set_pd_pdo_counts(total, fixed, pps, max_fixed_mv, max_pps_mv);
        let nine_volts = usbpd::units::ElectricPotential::new::<millivolt>(9_000);
        let one_amp = usbpd::units::ElectricCurrent::new::<milliampere>(1_000);
        let usable = source_capabilities.pdos().iter().any(|pdo| match pdo {
            PowerDataObject::FixedSupply(fixed) => {
                fixed.voltage() == nine_volts && fixed.max_current() >= one_amp
            }
            PowerDataObject::Augmented(Augmented::Spr(pps)) => {
                pps.min_voltage() <= nine_volts
                    && pps.max_voltage() >= nine_volts
                    && pps.max_current() >= one_amp
            }
            _ => false,
        });
        if !usable {
            set_sink_status(SinkStatus::SourceUnsupported);
        }
    }

    async fn request(&mut self, source_capabilities: &SourceCapabilities) -> PowerSource {
        set_pd_stage(7);
        // The PPS contract has to be refreshed before the sink's periodic
        // timer expires, so the number of calls is itself the evidence that
        // the keep-alive ran.
        PD_REQUEST_COUNT.fetch_add(1, Ordering::Relaxed);

        // Publish what the source actually offers so `input.pd_get` can show a
        // decoded capability list alongside the request.
        publish_source_pdos(source_capabilities);

        // A host-specified target takes precedence over the built-in policy.
        // When it cannot be satisfied the request falls back to vSafe5V and the
        // failure count records that the source rejected the target, so a
        // caller can tell "the source will not give me 12 V" from "nothing
        // happened".
        if let Some(target) = input_pd_target() {
            let current = if target.current_ma == 0 {
                CurrentRequest::Highest
            } else {
                CurrentRequest::Specific(usbpd::units::ElectricCurrent::new::<milliampere>(
                    target.current_ma,
                ))
            };
            let voltage = usbpd::units::ElectricPotential::new::<millivolt>(target.voltage_mv);
            let chosen = match target.protocol {
                InputPdProtocol::Fixed => PowerSource::new_fixed(
                    current,
                    VoltageRequest::Specific(voltage),
                    source_capabilities,
                ),
                InputPdProtocol::Pps => PowerSource::new_pps(current, voltage, source_capabilities),
            };
            match chosen {
                Ok(source) => {
                    match &source {
                        PowerSource::Pps(p) => {
                            self.last_pps_source = Some(*p);
                        }
                        _ => {
                            self.last_pps_source = None;
                        }
                    }
                    self.pps_refresh_at = Some(Instant::now());
                    self.requested = NineVoltKind::Fixed;
                    set_sink_status(SinkStatus::Requesting9V1A);
                    // Record what was actually asked for. On a board with no
                    // input sensing this is the only voltage the firmware can
                    // report; whether the source honoured it is read off the
                    // supply itself.
                    set_input_pd_contract(Some(InputPdTarget {
                        current_ma: resolve_target_current(target, source_capabilities),
                        ..target
                    }));
                    return source;
                }
                Err(_) => {
                    bump_pd_refresh_failures();
                    set_sink_status(SinkStatus::SourceUnsupported);
                    let fallback = InputPdTarget {
                        protocol: InputPdProtocol::Fixed,
                        voltage_mv: 5_000,
                        current_ma: 0,
                    };
                    set_input_pd_contract(Some(InputPdTarget {
                        current_ma: resolve_target_current(fallback, source_capabilities),
                        ..fallback
                    }));
                    return PowerSource::new_fixed(
                        CurrentRequest::Highest,
                        VoltageRequest::Safe5V,
                        source_capabilities,
                    )
                    .expect("source advertised the mandatory vSafe5V PDO");
                }
            }
        }

        let nine_volts = usbpd::units::ElectricPotential::new::<millivolt>(9_000);
        let one_amp = usbpd::units::ElectricCurrent::new::<milliampere>(1_000);

        let pps_covers_nine_volts = source_capabilities.pdos().iter().any(|pdo| match pdo {
            PowerDataObject::Augmented(Augmented::Spr(pps)) => {
                pps.min_voltage() <= nine_volts
                    && pps.max_voltage() >= nine_volts
                    && pps.max_current() >= one_amp
            }
            _ => false,
        });
        if pps_covers_nine_volts && PPS_REQUEST_ENABLED {
            // Two 20 mV steps below the nominal point, alternating, keep the
            // periodic Request a real voltage change while staying within the
            // converter tolerance of 9 V.
            self.pps_trim_mv = if self.pps_trim_mv == 0 { 20 } else { 0 };
            let trimmed = usbpd::units::ElectricPotential::new::<millivolt>(
                9_000 - u32::from(self.pps_trim_mv),
            );
            if let Ok(pps) = PowerSource::new_pps(
                CurrentRequest::Specific(one_amp),
                trimmed,
                source_capabilities,
            ) {
                self.requested = NineVoltKind::Pps;
                self.last_pps_source = match &pps {
                    PowerSource::Pps(p) => Some(*p),
                    _ => None,
                };
                self.pps_refresh_at = Some(Instant::now());
                set_sink_status(SinkStatus::Requesting9VPps1A);
                set_input_pd_contract(Some(InputPdTarget {
                    protocol: InputPdProtocol::Pps,
                    voltage_mv: 9_000,
                    current_ma: 1_000,
                }));
                return pps;
            }
        }

        if let Ok(fixed) = PowerSource::new_fixed(
            CurrentRequest::Specific(one_amp),
            VoltageRequest::Specific(nine_volts),
            source_capabilities,
        ) {
            self.requested = NineVoltKind::Fixed;
            set_sink_status(SinkStatus::Requesting9V1A);
            set_input_pd_contract(Some(InputPdTarget {
                protocol: InputPdProtocol::Fixed,
                voltage_mv: 9_000,
                current_ma: 1_000,
            }));
            return fixed;
        }

        self.requested = NineVoltKind::None;
        set_sink_status(SinkStatus::SourceUnsupported);
        PowerSource::new_fixed(
            CurrentRequest::Highest,
            VoltageRequest::Safe5V,
            source_capabilities,
        )
        .expect("source advertised the mandatory vSafe5V PDO")
    }

    async fn transition_power(&mut self, _accepted: &PowerSource) {
        // The request is only ever made for 9 V / 1 A, so an accepted request
        // means the source is moving to that contract. Boards with an input
        // ADC also confirm the rail; the tps-husb input has none.
        let measured = SINK_VBUS_NINE_VOLTS.load(Ordering::Acquire) != 0;
        let kind = self.requested;
        // Diagnostic switch: keep the contract visible but leave the USB path
        // open, so an input-parallel fault cannot masquerade as a PD fault.
        if !USB_INPUT_PATH_ENABLED {
            set_pd_stage(8);
            set_sink_status(match kind {
                NineVoltKind::Pps => SinkStatus::Contract9VPps1A,
                NineVoltKind::Fixed => SinkStatus::Contract9V1A,
                NineVoltKind::None => SinkStatus::SourceUnsupported,
            });
            return;
        }
        if kind != NineVoltKind::None && (measured || !INPUT_VOLTAGE_MEASURABLE) {
            self.enable_usb_input(true, kind).await;
        } else {
            self.disable_input();
        }
    }

    /// Drive the PPS keep-alive ourselves.
    ///
    /// The engine's own `SinkPPSPeriodic` timer never fired on this part, and a
    /// PPS contract that is not refreshed within 10 s may be withdrawn by the
    /// source. Polling at 50 ms and returning `RequestPower` every 4 s asks the
    /// engine to re-run `SelectCapability`, which sends a fresh Request with a
    /// 20 mV step. Returning `None` otherwise keeps the wait interruptible so
    /// the engine's receive path still gets serviced.
    async fn get_event(
        &mut self,
        _caps: &SourceCapabilities,
    ) -> usbpd::sink::device_policy_manager::Event {
        use usbpd::sink::device_policy_manager::Event;
        PD_GET_EVENT.fetch_add(1, Ordering::Relaxed);

        // A host-requested renegotiation asks the source to re-advertise its
        // capabilities, which drives the engine through EvaluateCapabilities
        // and therefore through `request()` again. Reusing the stored
        // PowerSource instead would replay the old contract and never pick up
        // the new target. This applies in automatic mode too, which is what
        // `pd_clear` relies on to return to the default policy.
        if take_renegotiation_request() {
            self.pps_refresh_at = None;
            self.last_pps_source = None;
            return Event::RequestSprSourceCapabilities;
        }

        // A manual PPS target needs the same keep-alive the built-in PPS policy
        // needs: the source withdraws a PPS contract that is not refreshed.
        if let Some(target) = input_pd_target() {
            if target.protocol != InputPdProtocol::Pps {
                Timer::after_millis(50).await;
                return Event::None;
            }
            let now = Instant::now();
            if let Some(last) = self.pps_refresh_at {
                if now.duration_since(last) < Duration::from_secs(4) {
                    Timer::after_millis(50).await;
                    return Event::None;
                }
            }
            self.pps_refresh_at = Some(now);
            return match self.last_pps_source {
                Some(pps) => {
                    PD_KEEPALIVE.fetch_add(1, Ordering::Relaxed);
                    Event::RequestPower(PowerSource::Pps(pps))
                }
                None => Event::None,
            };
        }

        if !PPS_REQUEST_ENABLED || self.requested != NineVoltKind::Pps {
            Timer::after_millis(50).await;
            return Event::None;
        }

        let now = Instant::now();
        if let Some(last) = self.pps_refresh_at {
            if now.duration_since(last) < Duration::from_secs(4) {
                Timer::after_millis(50).await;
                return Event::None;
            }
        }
        self.pps_refresh_at = Some(now);
        // The stored contract already carries the object position and source
        // identifier; re-request the same point so the source treats this as a
        // keep-alive on the existing PPS contract.
        match self.last_pps_source {
            Some(pps) => {
                PD_KEEPALIVE.fetch_add(1, Ordering::Relaxed);
                Event::RequestPower(PowerSource::Pps(pps))
            }
            None => Event::None,
        }
    }

    async fn hard_reset(&mut self) {
        self.requested = NineVoltKind::None;
        self.disable_input();
        set_sink_status(SinkStatus::Fault);
    }
}

/// Adapter from the typed FUSB302 FIFO API to `usbpd` 2.0's async Driver.
/// Hardware GoodCRC and retry are enabled by the PHY setup before this driver
/// is handed to the sink policy engine.
pub struct Fusb302UsbpdDriver<I2C> {
    phy: Fusb302<I2C>,
    active_cc: CcPin,
    vbus_present: bool,
}

impl<I2C> Fusb302UsbpdDriver<I2C> {
    pub const fn new(phy: Fusb302<I2C>, active_cc: CcPin) -> Self {
        Self {
            phy,
            active_cc,
            vbus_present: false,
        }
    }

    pub const fn set_vbus_present(&mut self, present: bool) {
        self.vbus_present = present;
    }

    pub fn into_inner(self) -> Fusb302<I2C> {
        self.phy
    }

    async fn sample_vbus(
        &mut self,
        threshold: fusb302::VbusThreshold,
    ) -> Result<fusb302::VbusComparator, fusb302::Error<I2C::Error>>
    where
        I2C: embedded_hal_async::i2c::I2c,
    {
        self.phy.configure_vbus_measurement(threshold).await?;
        let result = self.phy.read_vbus_comparator().await;
        // VBUS measurement disconnects MEAS_CC1/2. Restore the settled CC
        // route before the next PD packet, otherwise the PHY cannot receive
        // or transmit BMC after the first comparator sample.
        self.phy.set_measure_cc(Some(self.active_cc)).await?;
        self.phy.set_tx_cc(self.active_cc).await?;
        result
    }
}

impl<I2C> Driver for Fusb302UsbpdDriver<I2C>
where
    I2C: embedded_hal_async::i2c::I2c,
{
    const HAS_AUTO_GOOD_CRC: bool = true;
    const HAS_AUTO_RETRY: bool = true;

    async fn wait_for_vbus(&mut self) {
        if self.vbus_present {
            return;
        }
        loop {
            match self.sample_vbus(fusb302::VbusThreshold::VSAFE5).await {
                Ok(fusb302::VbusComparator::AboveThreshold) => {
                    self.vbus_present = true;
                    info!("tps-fusb U10 VBUS comparator above vSafe5 threshold");
                    set_sink_status(SinkStatus::Detached);
                    return;
                }
                Ok(fusb302::VbusComparator::AtOrBelowThreshold) => {
                    Timer::after_millis(5).await;
                }
                Err(_) => {
                    set_sink_status(SinkStatus::Fault);
                    Timer::after_millis(20).await;
                }
            }
        }
    }

    async fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, DriverRxError> {
        loop {
            match self.phy.receive().await {
                Ok(Some(packet)) => {
                    info!("tps-fusb U10 PD packet header={=u16:04x}", packet.header());
                    if self.vbus_present {
                        let measured_above = matches!(
                            self.sample_vbus(fusb302::VbusThreshold::NINE_VOLTS_MIN)
                                .await,
                            Ok(fusb302::VbusComparator::AboveThreshold)
                        );
                        SINK_VBUS_NINE_VOLTS.store(measured_above as u8, Ordering::Release);
                    }
                    let payload = packet.payload();
                    let needed = payload.len() + 2;
                    if buffer.len() < needed {
                        return Err(DriverRxError::Discarded);
                    }
                    buffer[..2].copy_from_slice(&packet.header().to_le_bytes());
                    buffer[2..needed].copy_from_slice(payload);
                    return Ok(needed);
                }
                Ok(None) => Timer::after_millis(1).await,
                Err(fusb302::Error::Receive(_)) => return Err(DriverRxError::Discarded),
                Err(_) => return Err(DriverRxError::HardReset),
            }
        }
    }

    async fn transmit(&mut self, data: &[u8]) -> Result<(), DriverTxError> {
        if data.len() < 2 {
            return Err(DriverTxError::Discarded);
        }
        let header = u16::from_le_bytes([data[0], data[1]]);
        let packet = PdPacket::new(SopType::Sop, header, &data[2..])
            .map_err(|_| DriverTxError::Discarded)?;
        self.phy
            .transmit(&packet)
            .await
            .map_err(|_| DriverTxError::Discarded)
    }

    async fn transmit_hard_reset(&mut self) -> Result<(), DriverTxError> {
        self.phy
            .transmit_hard_reset()
            .await
            .map_err(|_| DriverTxError::HardReset)
    }
}

/// `usbpd` driver over the HUSB311 sink TCPC (`tps-husb` U10).
///
/// The HUSB311 is a pure PHY: it carries messages the TCPM constructs. This
/// adapter therefore owns no policy. It maps the shared `usbpd` driver
/// contract onto the typed `husb311` driver and keeps the VBUS comparator
/// observation that decides when the input path may close.
pub struct Husb311UsbpdDriver<I2C> {
    phy: husb311::Husb311<I2C>,
    vbus_present: bool,
}

impl<I2C> Husb311UsbpdDriver<I2C>
where
    I2C: embedded_hal_async::i2c::I2c,
{
    pub fn new(phy: husb311::Husb311<I2C>) -> Self {
        Self {
            phy,
            vbus_present: false,
        }
    }

    /// Sample the VBUS-present comparator. The part exposes no VBUS ADC, so
    /// this is the only voltage fact it can report.
    async fn vbus_present(&mut self) -> bool {
        match self.phy.power_status().await {
            Ok(status) => status.vbus_present(),
            Err(_) => false,
        }
    }

    /// Record the raw CC and power registers for the serial diagnostics view.
    async fn refresh_status(&mut self) {
        if let Ok(power) = self.phy.power_status().await {
            PD_POWER_BITS.store(power.bits(), Ordering::Release);
        }
        if let Ok(cc) = self.phy.cc_status().await {
            PD_CC_BITS.store(cc.bits(), Ordering::Release);
        }
        if let Ok(alert) = self.phy.alert().await {
            PD_ALERT_BITS.store(alert.bits(), Ordering::Release);
        }
    }
}

impl<I2C> Driver for Husb311UsbpdDriver<I2C>
where
    I2C: embedded_hal_async::i2c::I2c,
{
    const HAS_AUTO_GOOD_CRC: bool = true;
    const HAS_AUTO_RETRY: bool = true;

    async fn wait_for_vbus(&mut self) {
        if self.vbus_present {
            return;
        }
        loop {
            self.refresh_status().await;
            if self.vbus_present().await {
                self.vbus_present = true;
                info!("tps-husb U10 VBUS present comparator asserted");
                set_pd_stage(5);
                set_sink_status(SinkStatus::Detached);
                return;
            }
            Timer::after_millis(10).await;
        }
    }

    async fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, DriverRxError> {
        loop {
            let polls = PD_RX_POLLS.fetch_add(1, Ordering::Relaxed);
            if polls % 25 == 0 {
                if let Ok(count) = self.phy.rx_byte_count().await {
                    PD_RX_COUNT.store(count, Ordering::Release);
                }
                if let Ok(alert) = self.phy.alert().await {
                    PD_ALERT_BITS.store(alert.bits(), Ordering::Release);
                }
            }
            match self.phy.receive().await {
                Ok(Some(packet)) => {
                    set_pd_stage(14);
                    let header = packet.header().to_le_bytes();
                    let payload = packet.payload();
                    if 2 + payload.len() > buffer.len() {
                        return Err(DriverRxError::Discarded);
                    }
                    buffer[..2].copy_from_slice(&header);
                    buffer[2..2 + payload.len()].copy_from_slice(payload);
                    info!("tps-husb U10 PD packet header={=u16:04x}", packet.header());
                    return Ok(2 + payload.len());
                }
                Ok(None) => Timer::after_millis(2).await,
                Err(error) => {
                    // A bus fault and a protocol problem are different: a
                    // dropped message is recoverable, a failed transfer means
                    // the PHY or its wiring is gone and the policy engine has
                    // to restart the whole port.
                    set_pd_stage(21);
                    if matches!(error, husb311::Error::I2c(_)) {
                        PD_RX_BUS_ERRORS.fetch_add(1, Ordering::Relaxed);
                        set_sink_status(SinkStatus::Fault);
                        return Err(DriverRxError::HardReset);
                    }
                    PD_RX_PROTOCOL_ERRORS.fetch_add(1, Ordering::Relaxed);
                    return Err(DriverRxError::Discarded);
                }
            }
        }
    }

    async fn transmit(&mut self, data: &[u8]) -> Result<(), DriverTxError> {
        if data.len() < 2 {
            return Err(DriverTxError::Discarded);
        }
        let header = u16::from_le_bytes([data[0], data[1]]);
        let packet = husb311::PdPacket::new(husb311::FrameType::Sop, header, &data[2..])
            .map_err(|_| DriverTxError::Discarded)?;
        self.phy
            .transmit(&packet)
            .await
            .map_err(|_| DriverTxError::Discarded)
    }

    async fn transmit_hard_reset(&mut self) -> Result<(), DriverTxError> {
        self.phy
            .hard_reset()
            .await
            .map_err(|_| DriverTxError::HardReset)
    }
}
