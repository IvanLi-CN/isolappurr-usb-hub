#![no_std]
#![no_main]

use core::fmt::Write as _;

use embassy_executor::Spawner;
use embassy_time::Duration as EmbassyDuration;
use embedded_hal_async::i2c::I2c as AsyncI2c;
use esp_hal::clock::CpuClock;
use esp_hal::gpio::{Flex, Level, Output, OutputConfig};
use esp_hal::i2c::master::{Config as I2cConfig, I2c, SoftwareTimeout};
use esp_hal::time::{Duration as HalDuration, Rate};
use esp_hal::usb::usb_serial_jtag::{Config as UsbConfig, UsbSerialJtag};
use fusb302::Fusb302;
use husb311::Husb311;
use ina226::INA226;

use isolapurr_firmware_core::hardware_discovery::{
    Fusb302Evidence, HardwareDiscoveryV1, Husb311Evidence, INA226_U17_ADDRESS_7BIT, Ina226Evidence,
};

use {esp_backtrace as _, esp_println as _};

esp_bootloader_esp_idf::esp_app_desc!();

/// Adapt the blocking I2C peripheral to the async driver traits used by the
/// typed FUSB302, HUSB311, and INA226 crates. Each operation completes
/// synchronously, so the probe never needs an I2C interrupt handler.
struct BlockingAsyncI2c<I2C>(I2C);

impl<I2C> embedded_hal_async::i2c::ErrorType for BlockingAsyncI2c<I2C>
where
    I2C: embedded_hal::i2c::ErrorType,
{
    type Error = I2C::Error;
}

impl<I2C> AsyncI2c for BlockingAsyncI2c<I2C>
where
    I2C: embedded_hal::i2c::I2c,
{
    async fn transaction(
        &mut self,
        address: u8,
        operations: &mut [embedded_hal_async::i2c::Operation<'_>],
    ) -> Result<(), Self::Error> {
        self.0.transaction(address, operations)
    }
}

#[esp_rtos::main]
async fn main(_spawner: Spawner) {
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);
    // One PSRAM instance owns the peripheral; the allocator registers the same
    // mapped region, so init and the heap cannot disagree.
    let psram =
        esp_hal::psram::Psram::new(peripherals.PSRAM, esp_hal::psram::PsramConfig::default());
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 64 * 1024);
    esp_alloc::psram_allocator!(&psram);
    let timg0 = esp_hal::timer::timg::TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0);

    let mut usb = UsbSerialJtag::new(
        peripherals.USB_DEVICE,
        peripherals.GPIO20,
        peripherals.GPIO19,
        UsbConfig::default(),
    )
    .expect("USB serial/JTAG init");
    let _ = usb.write(b"PROBE_START\n");
    let _ = usb.flush();

    // This image is a recovery probe, so it owns only the common restrictive
    // GPIO vector and never instantiates a profile-specific controller.
    let _vin_en = Output::new(peripherals.GPIO34, Level::Low, OutputConfig::default());
    let _vin_sel = Output::new(peripherals.GPIO35, Level::Low, OutputConfig::default());
    let _vbus_gate = Output::new(peripherals.GPIO36, Level::Low, OutputConfig::default());
    let _ce_tps = Output::new(peripherals.GPIO37, Level::High, OutputConfig::default());
    let _p2_ced = Output::new(peripherals.GPIO2, Level::High, OutputConfig::default());
    let _p1_ced = Output::new(peripherals.GPIO4, Level::High, OutputConfig::default());
    let _p1_esp = Output::new(peripherals.GPIO5, Level::Low, OutputConfig::default());
    let _p1_en_n = Output::new(peripherals.GPIO16, Level::High, OutputConfig::default());
    let _blk = Output::new(peripherals.GPIO15, Level::High, OutputConfig::default());
    let _buzzer = Output::new(peripherals.GPIO21, Level::Low, OutputConfig::default());
    let mut _gpio47 = Flex::new(peripherals.GPIO47);
    _gpio47.set_level(Level::High);
    _gpio47.set_output_enable(false);
    _gpio47.set_input_enable(true);

    let i2c0 = I2c::new(
        peripherals.I2C0,
        I2cConfig::default()
            .with_frequency(Rate::from_khz(400))
            .with_software_timeout(SoftwareTimeout::Transaction(HalDuration::from_millis(20))),
    )
    .unwrap()
    .with_sda(peripherals.GPIO39)
    .with_scl(peripherals.GPIO40);
    let i2c1 = I2c::new(
        peripherals.I2C1,
        I2cConfig::default()
            .with_frequency(Rate::from_khz(400))
            .with_software_timeout(SoftwareTimeout::Transaction(HalDuration::from_millis(20))),
    )
    .unwrap()
    .with_sda(peripherals.GPIO8)
    .with_scl(peripherals.GPIO9);
    let mut i2c0 = BlockingAsyncI2c(i2c0);
    let mut i2c1 = BlockingAsyncI2c(i2c1);

    // U17 shares I2C0 (`SDA2/SCL2`) with the typed inputs on `tps-fusb` and
    // `tps-husb`, and sits on the system bus (I2C1) on `tps-sw`. Both reads are
    // fixed-address and read-only; the first acknowledged pair is the placement
    // in use, so a `tps-sw` board stays resolvable from this probe.
    let u17_ina226 = {
        let on_i2c0 = ina_id(&mut i2c0).await;
        if on_i2c0.positive() {
            on_i2c0
        } else {
            ina_id(&mut i2c1).await
        }
    };
    let observed = HardwareDiscoveryV1 {
        u10_fusb: fusb_id(&mut i2c0).await,
        u10_husb311: husb_id(&mut i2c0).await,
        u11_fusb: fusb_id(&mut i2c1).await,
        u17_ina226,
    };
    let state = observed.classify();
    let mut discovery = heapless::String::<768>::new();
    let _ = write!(
        discovery,
        "{{\"state\":\"{}\",\"detectedProfile\":",
        state.as_str()
    );
    match state.detected_profile() {
        Some(profile) => {
            let _ = write!(discovery, "\"{}\"", profile.as_str());
        }
        None => {
            let _ = discovery.push_str("null");
        }
    }
    let _ = discovery.push_str(",\"evidence\":[");
    for (index, item) in observed.evidence().iter().enumerate() {
        if index > 0 {
            let _ = discovery.push(',');
        }
        let _ = write!(
            discovery,
            "{{\"location\":\"{}\",\"address\":\"0x{:02x}\",\"result\":\"{}\",\"stableReads\":{}}}",
            item.location,
            item.address_7bit,
            item.result.as_str(),
            item.stable_reads
        );
    }
    let _ = discovery.push_str("]}");

    // The probe answers `info` so a host preflight can keep addressing it after
    // it has been written over the running image. `compiledProfile` is null:
    // the probe is not a build of any profile, so it must not claim one.
    let mut reply = heapless::String::<1024>::new();
    let _ = write!(
        reply,
        "{{\"id\":\"probe\",\"ok\":true,\"result\":{{\"diagnostics\":true,\"device\":{{\"device_id\":\"probe\",\"variant\":\"board-topology-probe\",\"firmware\":{{\"name\":\"board-topology-probe\",\"version\":\"0.1.0\"}},\"hardware\":{{\"schema\":1,\"compiledProfile\":null,\"discovery\":{},\"compatibility\":\"not_verified\",\"hardwareCapabilities\":{{}},\"firmwareCapabilities\":{{\"safeDiagnostics\":true}}}}}}}}}}\n",
        discovery.as_str()
    );

    let mut body = heapless::String::<1100>::new();
    let _ = write!(
        body,
        "{{\"boardTopologyProbe\":true,\"hardware\":{{\"schema\":1,\"compiledProfile\":null,\"discovery\":{},\"compatibility\":\"not_verified\",\"hardwareCapabilities\":{{}},\"firmwareCapabilities\":{{\"safeDiagnostics\":true}}}}}}\n",
        discovery.as_str()
    );

    let mut usb = usb.into_async();
    let mut line = heapless::String::<256>::new();
    let mut rx = [0u8; 64];
    let mut next_emit = embassy_time::Instant::now();
    loop {
        // Idle beacon: keeps the probe addressable without a host request.
        if embassy_time::Instant::now() >= next_emit {
            let _ = usb.write_async(body.as_bytes()).await;
            let _ = usb.flush_async().await;
            next_emit = embassy_time::Instant::now() + EmbassyDuration::from_millis(100);
        }
        let n = match embassy_time::with_timeout(
            EmbassyDuration::from_millis(100),
            usb.read_async(&mut rx),
        )
        .await
        {
            Ok(Ok(n)) => n,
            _ => 0,
        };
        for byte in &rx[..n] {
            if *byte == b'\n' {
                if line.contains("\"method\":\"info\"") {
                    let _ = usb.write_async(reply.as_bytes()).await;
                    let _ = usb.flush_async().await;
                }
                line.clear();
            } else if line.len() < line.capacity() {
                let _ = line.push(*byte as char);
            }
        }
    }
}

async fn fusb_id<I2C: AsyncI2c>(i2c: &mut I2C) -> Fusb302Evidence {
    let mut device = Fusb302::new(i2c);
    let first = device.device_id().await.ok().map(|id| id.bits());
    let second = device.device_id().await.ok().map(|id| id.bits());
    let acknowledged = first.is_some() && second.is_some();
    Fusb302Evidence {
        acknowledged,
        family_id: second.or(first),
        stable_reads: if acknowledged && first == second {
            2
        } else {
            0
        },
    }
}

async fn ina_id<I2C: AsyncI2c>(i2c: &mut I2C) -> Ina226Evidence {
    let mut device = INA226::new(i2c, INA226_U17_ADDRESS_7BIT);
    let first = device
        .manufacturer_id()
        .await
        .ok()
        .zip(device.die_id().await.ok());
    let second = device
        .manufacturer_id()
        .await
        .ok()
        .zip(device.die_id().await.ok());
    let acknowledged = first.is_some() && second.is_some();
    let identity = second.or(first);
    Ina226Evidence {
        acknowledged,
        manufacturer_id: identity.map(|ids| ids.0),
        die_id: identity.map(|ids| ids.1),
        stable_reads: if acknowledged && first == second {
            2
        } else {
            0
        },
    }
}

/// Probe the fixed HUSB311 input TCPC location with the typed driver.
async fn husb_id<I2C: AsyncI2c>(i2c: &mut I2C) -> Husb311Evidence {
    let mut controller = Husb311::new(&mut *i2c);
    let first = controller.identity().await.ok();
    let second = controller.identity().await.ok();
    let acknowledged = first.is_some() && second.is_some();
    let identity = second.or(first);
    Husb311Evidence {
        acknowledged,
        vendor_id: identity.map(|ids| ids.vendor_id),
        product_id: identity.map(|ids| ids.product_id),
        stable_reads: if acknowledged && first == second {
            2
        } else {
            0
        },
    }
}
