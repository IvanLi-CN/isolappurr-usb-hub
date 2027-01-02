#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]

#[path = "../board_profile.rs"]
mod board_profile;
#[path = "../hardware_discovery.rs"]
mod hardware_discovery;
#[path = "firmware_main/mcu_temperature.rs"]
#[cfg(feature = "board_tps_sw")]
mod mcu_temperature;
#[path = "../spi_device.rs"]
#[cfg(feature = "board_tps_sw")]
mod spi_device;

// Enable heap allocations (String, Vec, etc.) only when the experimental
// net_http feature is used for Wi‑Fi + mDNS + HTTP (Plan #0003).
#[cfg(feature = "net_http")]
extern crate alloc;

// Optional Wi‑Fi + mDNS + HTTP support; compiled only when `net_http` feature is set.
#[cfg(feature = "net_http")]
#[path = "../mdns.rs"]
mod mdns;
#[cfg(feature = "net_http")]
#[path = "../net.rs"]
mod net;

const BUILD_GIT_SHA: &str = env!("USB_HUB_BUILD_GIT_SHA");
const BUILD_GIT_SHA_FULL: &str = env!("USB_HUB_BUILD_GIT_SHA_FULL");
#[cfg(feature = "board_tps_sw")]
const BUILD_GIT_REF: &str = env!("USB_HUB_BUILD_GIT_REF");
const BUILD_GIT_DIRTY: &str = env!("USB_HUB_BUILD_GIT_DIRTY");
#[cfg(feature = "board_tps_sw")]
const BUILD_PROFILE: &str = env!("USB_HUB_BUILD_PROFILE");

use core::cell::RefCell;
#[cfg(feature = "net_http")]
use core::fmt::Write as _;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use critical_section::Mutex;
#[cfg(feature = "board_tps_sw")]
use defmt::debug;
use defmt::info;
use embassy_executor::Spawner;
#[cfg(feature = "net_http")]
use embassy_futures::select::{Either, select};
#[cfg(feature = "net_http")]
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::Timer;
use esp_hal::clock::CpuClock;
#[cfg(feature = "board_tps_sw")]
use esp_hal::dma::aligned::DmaAlignedMut;
#[cfg(feature = "board_tps_sw")]
use esp_hal::dma::{DmaRxBuf, DmaTxBuf};
#[cfg(feature = "board_tps_sw")]
use esp_hal::dma_buffers;
#[cfg(feature = "board_tps_sw")]
use esp_hal::gpio::{AnyPin, DriveMode, Event, InputConfig, Io, Pull};
use esp_hal::gpio::{Flex, Input, Level, Output, OutputConfig};
use esp_hal::i2c::master::{Config as I2cConfig, I2c, SoftwareTimeout};
#[cfg(feature = "board_tps_sw")]
use esp_hal::spi::Mode;
#[cfg(feature = "board_tps_sw")]
use esp_hal::spi::master::{Config as SpiConfig, Spi};
use esp_hal::time::{Duration, Instant, Rate};
use esp_hal::timer::timg::TimerGroup;
#[cfg(feature = "net_http")]
use esp_hal::usb::usb_serial_jtag::{Config as UsbConfig, UsbSerialJtag};
use esp_hal::{handler, ram};
use isolapurr_firmware_core::api_contract::{
    PORT_CAPABILITY_SCHEMA_V1, write_firmware_build_json, write_port_capabilities_json,
};
use isolapurr_firmware_core::hardware_discovery::{HardwareDiscoveryV1, ProfileCompatibility};
#[cfg(all(feature = "net_http", feature = "board_tps_sw"))]
use isolapurr_firmware_core::identify::IdentifyState;
#[cfg(feature = "board_tps_sw")]
use isolapurr_firmware_core::sw2303_power_gate::Sw2303PowerGate;
#[cfg(feature = "board_tps_sw")]
use isolapurr_usb_hub::buzzer::ledc::LedcBuzzer;
#[cfg(feature = "board_tps_husb")]
use isolapurr_usb_hub::buzzer::ledc::LedcBuzzer;
#[cfg(feature = "board_tps_sw")]
use isolapurr_usb_hub::display_ui::{
    ActiveLowBacklight, DASHBOARD_BG_RGB8, DisplayUi, EspHalSpinTimer, NormalUiPort,
    NormalUiPortBadge, NormalUiPortMode, NormalUiSnapshot, UsbCDisplayInput, resolve_usb_c_display,
};
use isolapurr_usb_hub::display_ui::{NormalUiField, WORKBUF_SIZE};
#[cfg(feature = "net_http")]
use isolapurr_usb_hub::idle_bias::{
    IDLE_BIAS_POINT_COUNT, IdleBiasCalibration, IdleBiasMetadata, corrected_current_ma,
    corrected_power_mw,
};
#[cfg(all(feature = "net_http", feature = "board_tps_sw"))]
use isolapurr_usb_hub::idle_bias::{
    IDLE_BIAS_SAMPLE_COUNT, IDLE_BIAS_SAMPLE_INTERVAL_MS, IDLE_BIAS_SETTLE_WINDOW_MS,
    average_current_ma, idle_bias_point_voltage_mv,
};
use isolapurr_usb_hub::pd_i2c::I2cAllowlist;
use isolapurr_usb_hub::pd_i2c::PowerRequest;
#[cfg(feature = "board_tps_sw")]
use isolapurr_usb_hub::pd_i2c::PowerSetpoint;
#[cfg(feature = "board_tps_sw")]
use isolapurr_usb_hub::pd_i2c::TPS55288_ADDR_7BIT;
use isolapurr_usb_hub::pd_i2c::sw2303::EnableProfileStatus;
#[cfg(feature = "board_tps_sw")]
use isolapurr_usb_hub::pd_i2c::sw2303::{
    apply_enable_profile, apply_line_compensation, read_power_request, set_path_control,
    trigger_cc_un_driving,
};
#[cfg(feature = "board_tps_sw")]
use isolapurr_usb_hub::pd_i2c::tps55288::{
    TpsApplyState, apply_cable_compensation, apply_light_load_mode, apply_setpoint,
    boot_supply_setpoint, power_request_to_setpoint, quantize_ilim_ma_floor_with_margin,
    stop_output_and_enable_discharge,
};
#[cfg(feature = "board_tps_sw")]
use isolapurr_usb_hub::power_config::{
    MANUAL_DEFAULT_CURRENT_MA, Sw2303CapabilityReadback, Sw2303PathControl,
    clamp_manual_current_ma, quantize_manual_voltage_mv, resolve_manual_path_control,
};
use isolapurr_usb_hub::power_config::{PowerConfig, TpsMode};
#[cfg(feature = "board_tps_sw")]
use isolapurr_usb_hub::prompt_tone::{
    DEFAULT_DUTY_PCT, DEFAULT_FREQ_HZ, ErrorKind, InitWarnReason, PromptToneManager, SafetyKind,
    SoundEvent,
};
#[cfg(feature = "board_tps_husb")]
use isolapurr_usb_hub::prompt_tone::{
    DEFAULT_DUTY_PCT, DEFAULT_FREQ_HZ, PromptToneManager, SoundEvent,
};
#[cfg(feature = "net_http")]
use isolapurr_usb_hub::provisioning;
use isolapurr_usb_hub::release_version;
#[cfg(feature = "board_tps_sw")]
use isolapurr_usb_hub::telemetry::NormalUiTelemetrySampler;
use isolapurr_usb_hub::telemetry::{Field, TelemetryI2cAllowlist};
#[cfg(feature = "board_tps_sw")]
use isolapurr_usb_hub::thermal::{
    THERMAL_SAMPLE_INTERVAL_MS, ThermalController, ThermalState, ThermalTelemetry,
    clamp_manual_current_limit_ma, current_limit_ma_for_power_watts,
};

#[cfg(feature = "net_http")]
use isolapurr_usb_hub::telemetry::PortMetrics;
use {esp_backtrace as _, esp_println as _};

#[cfg(feature = "board_tps_sw")]
use mcu_temperature::Esp32S3TemperatureSensor;
#[cfg(feature = "board_tps_sw")]
use spi_device::CsSpiDevice;

// This creates a default app-descriptor required by the esp-idf bootloader.
// For more information see: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html#application-description>
esp_bootloader_esp_idf::esp_app_desc!();

static mut DISPLAY_WORKBUF: [u8; WORKBUF_SIZE] = [0; WORKBUF_SIZE];
static TPS_INT: Mutex<RefCell<Option<Input>>> = Mutex::new(RefCell::new(None));
static TPS_INT_DIRTY: AtomicBool = AtomicBool::new(false);
static HARDWARE_DISCOVERY: Mutex<RefCell<Option<HardwareDiscoveryV1>>> =
    Mutex::new(RefCell::new(None));
#[cfg(feature = "net_http")]
static PSRAM_SIZE_BYTES: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "board_tps_husb")]
static HUSB_I2C0_BUS: static_cell::StaticCell<
    embassy_sync_08::mutex::Mutex<
        embassy_sync_08::blocking_mutex::raw::NoopRawMutex,
        isolapurr_usb_hub::pd_i2c::I2cAllowlist<esp_hal::i2c::master::I2c<'static, esp_hal::Async>>,
    >,
> = static_cell::StaticCell::new();
#[cfg(feature = "board_tps_husb")]
static HUSB_I2C1_BUS: static_cell::StaticCell<
    embassy_sync_08::mutex::Mutex<
        embassy_sync_08::blocking_mutex::raw::NoopRawMutex,
        isolapurr_usb_hub::telemetry::TelemetryI2cAllowlist<
            esp_hal::i2c::master::I2c<'static, esp_hal::Async>,
        >,
    >,
> = static_cell::StaticCell::new();

pub(crate) fn set_hardware_discovery(discovery: HardwareDiscoveryV1) {
    critical_section::with(|cs| {
        HARDWARE_DISCOVERY.borrow(cs).replace(Some(discovery));
    });
}

/// The complete read-only observations. Nothing is inferred before the probe
/// has run: an empty observation set classifies as `unknown`.
pub(crate) fn hardware_discovery() -> HardwareDiscoveryV1 {
    critical_section::with(|cs| HARDWARE_DISCOVERY.borrow(cs).borrow().unwrap_or_default())
}
#[cfg(feature = "net_http")]
#[derive(Clone, Copy)]
enum WifiProvisioningCommand {
    Store(provisioning::WifiCredentials),
    Clear,
}

#[cfg(feature = "net_http")]
static WIFI_PROVISIONING_PENDING: Mutex<RefCell<Option<WifiProvisioningCommand>>> =
    Mutex::new(RefCell::new(None));

#[cfg(feature = "net_http")]
static WIFI_PROVISIONING_RESULT: Signal<CriticalSectionRawMutex, bool> = Signal::new();

#[cfg(feature = "net_http")]
static USB_C_ROUTE_RESULT: Signal<CriticalSectionRawMutex, bool> = Signal::new();

#[cfg(feature = "net_http")]
static POWER_CONFIG_RESULT: Signal<CriticalSectionRawMutex, bool> = Signal::new();

#[cfg(feature = "net_http")]
static POWER_RUNTIME_RESULT: Signal<CriticalSectionRawMutex, bool> = Signal::new();

#[cfg(feature = "net_http")]
static IDLE_BIAS_RESULT: Signal<CriticalSectionRawMutex, bool> = Signal::new();

#[cfg(feature = "net_http")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsResetResult {
    Complete,
    Partial,
    Failed,
}

#[cfg(feature = "net_http")]
static SETTINGS_RESET_RESULT: Signal<CriticalSectionRawMutex, SettingsResetResult> = Signal::new();

#[cfg(feature = "net_http")]
static DEVICE_NAME_RESULT: Signal<CriticalSectionRawMutex, bool> = Signal::new();

#[cfg(feature = "net_http")]
static WIFI_CREDENTIALS_CACHE: Mutex<RefCell<Option<provisioning::WifiCredentials>>> =
    Mutex::new(RefCell::new(None));

#[cfg(feature = "net_http")]
static REBOOT_PENDING: AtomicBool = AtomicBool::new(false);

include!("firmware_main/usb_console.inc");
include!("firmware_main/safe_mismatch_console.inc");
include!("firmware_main/pd_source_status.inc");
#[cfg(feature = "board_tps_husb")]
include!("firmware_main/husb_source_runtime.inc");
include!("firmware_main/usb_console_port_action.inc");

include!("firmware_main/ui_runtime.inc");

#[esp_rtos::main]
async fn main(_spawner: Spawner) {
    #[cfg(feature = "board_tps_sw")]
    {
        include!("firmware_main/main_runtime.inc")
    }
    #[cfg(feature = "board_tps_fusb")]
    {
        include!("firmware_main/fusb_runtime.inc")
    }
    #[cfg(feature = "board_tps_husb")]
    {
        include!("firmware_main/husb_runtime.inc")
    }
}
