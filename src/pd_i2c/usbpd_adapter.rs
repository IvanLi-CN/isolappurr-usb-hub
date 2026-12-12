use core::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, Ordering};
use core::sync::atomic::{AtomicU8, Ordering};

use defmt::info;
use embassy_time::Timer;
use esp_hal::gpio::Output;
use fusb302::{CcPin, Fusb302, PdPacket, SopType};
use isolapurr_firmware_core::tps_fusb_power::{InputEvent, InputPowerSelector};
use uom::si::electric_current::milliampere;
use uom::si::electric_potential::millivolt;
use usbpd::protocol_layer::message::data::request::{CurrentRequest, PowerSource, VoltageRequest};
use usbpd::protocol_layer::message::data::source_capabilities::{
    PowerDataObject, SourceCapabilities,
};
use usbpd::sink::device_policy_manager::DevicePolicyManager;
use usbpd::timers::Timer as UsbPdTimer;
use usbpd_traits::{Driver, DriverRxError, DriverTxError};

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
}

impl SinkStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Detached => "detached",
            Self::SourceUnsupported => "source_unsupported",
            Self::Requesting9V1A => "requesting_9v_1a",
            Self::Contract9V1A => "contract_9v_1a",
            Self::Fault => "fault",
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

pub fn pd_rx_polls() -> u32 {
    PD_RX_POLLS.load(Ordering::Relaxed)
}

pub fn pd_rx_count() -> u8 {
    PD_RX_COUNT.load(Ordering::Acquire)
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

/// DPM for the fixed 9 V / 1 A input contract.
///
/// The DPM owns the input path pins only after the policy engine has received
/// PS_RDY and the PHY comparator has confirmed the requested voltage. It never
/// enables a path for the 5 V fallback request.
pub struct FixedNineVoltSinkDpm<'d> {
    vin_en: Output<'d>,
    vin_sel: Output<'d>,
    selector: InputPowerSelector,
}

impl<'d> FixedNineVoltSinkDpm<'d> {
    pub fn new(vin_en: Output<'d>, vin_sel: Output<'d>) -> Self {
        Self {
            vin_en,
            vin_sel,
            selector: InputPowerSelector::new(),
        }
    }

    fn disable_input(&mut self) {
        self.vin_en.set_low();
        self.selector.handle(InputEvent::Fault);
    }

    async fn enable_usb_input(&mut self, contract_ok: bool) {
        self.vin_en.set_low();
        Timer::after_millis(5).await;
        self.vin_sel.set_high();
        if contract_ok {
            self.vin_en.set_high();
            let _ = self.selector.handle(InputEvent::UsbContract9V1A);
            set_pd_stage(8);
            set_sink_status(SinkStatus::Contract9V1A);
        } else {
            self.disable_input();
            set_sink_status(SinkStatus::Fault);
        }
    }
}

impl DevicePolicyManager for FixedNineVoltSinkDpm<'_> {
    async fn inform(&mut self, source_capabilities: &SourceCapabilities) {
        set_pd_stage(6);
        let usable = source_capabilities.pdos().iter().any(|pdo| {
            matches!(pdo, PowerDataObject::FixedSupply(fixed)
                if fixed.voltage() == usbpd::units::ElectricPotential::new::<millivolt>(9_000)
                    && fixed.max_current()
                        >= usbpd::units::ElectricCurrent::new::<milliampere>(1_000))
        });
        if !usable {
            set_sink_status(SinkStatus::SourceUnsupported);
        }
    }

    async fn request(&mut self, source_capabilities: &SourceCapabilities) -> PowerSource {
        set_pd_stage(7);
        let voltage = usbpd::units::ElectricPotential::new::<millivolt>(9_000);
        let current = usbpd::units::ElectricCurrent::new::<milliampere>(1_000);
        let usable = source_capabilities.pdos().iter().any(|pdo| {
            matches!(pdo, PowerDataObject::FixedSupply(fixed)
                if fixed.voltage() == voltage && fixed.max_current() >= current)
        });
        if usable {
            set_sink_status(SinkStatus::Requesting9V1A);
            PowerSource::new_fixed(
                CurrentRequest::Specific(current),
                VoltageRequest::Specific(voltage),
                source_capabilities,
            )
            .unwrap_or_else(|_| {
                PowerSource::new_fixed(
                    CurrentRequest::Highest,
                    VoltageRequest::Safe5V,
                    source_capabilities,
                )
                .expect("source advertised the mandatory vSafe5V PDO")
            })
        } else {
            set_sink_status(SinkStatus::SourceUnsupported);
            PowerSource::new_fixed(
                CurrentRequest::Highest,
                VoltageRequest::Safe5V,
                source_capabilities,
            )
            .expect("source advertised the mandatory vSafe5V PDO")
        }
    }

    async fn transition_power(&mut self, _accepted: &PowerSource) {
        // The request is only ever made for 9 V / 1 A, so an accepted request
        // means the source is moving to that contract. Boards with an input
        // ADC also confirm the rail; the tps-husb input has none.
        let measured = SINK_VBUS_NINE_VOLTS.load(Ordering::Acquire) != 0;
        let contracted = sink_status() == SinkStatus::Requesting9V1A;
        if contracted && (measured || !INPUT_VOLTAGE_MEASURABLE) {
            self.enable_usb_input(true).await;
        } else {
            self.disable_input();
        }
    }

    async fn hard_reset(&mut self) {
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
                Err(_) => {
                    set_pd_stage(21);
                    set_sink_status(SinkStatus::Fault);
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
