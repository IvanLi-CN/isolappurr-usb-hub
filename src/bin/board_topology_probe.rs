#![no_std]
#![no_main]

use core::fmt::Write as _;

use embedded_hal_async::i2c::I2c as AsyncI2c;
use esp_hal::clock::CpuClock;
use esp_hal::delay::Delay;
use esp_hal::gpio::{Flex, Level, Output, OutputConfig};
use esp_hal::i2c::master::{Config as I2cConfig, I2c, SoftwareTimeout};
use esp_hal::time::{Duration, Rate};
use esp_hal::usb_serial_jtag::UsbSerialJtag;
use fusb302::Fusb302;
use ina226::INA226;

use isolapurr_firmware_core::hardware_discovery::{
    Fusb302Evidence, HUSB311_ADDRESS_7BIT, HUSB311_PRODUCT_ID_REGISTER, HUSB311_VENDOR_ID_REGISTER,
    HardwareDiscoveryV1, Husb311Evidence, INA226_U17_ADDRESS_7BIT, Ina226Evidence,
};

use {esp_backtrace as _, esp_println as _};

esp_bootloader_esp_idf::esp_app_desc!();

/// Adapt the blocking I2C peripheral to the async driver traits used by the
/// typed FUSB302 and INA226 crates. Each operation completes synchronously;
/// this avoids requiring an RTOS scheduler in the RAM-only probe image.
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

#[esp_hal::main]
fn main() -> ! {
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);
    let delay = Delay::new();
    let mut usb = UsbSerialJtag::new(peripherals.USB_DEVICE);
    // Keep the first observable event before I2C so a host can distinguish a
    // loader/startup failure from a topology transaction failure.
    esp_println::println!("PROBE_START");
    let _ = usb.write(b"PROBE_START\n");
    let _ = usb.flush_tx();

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
            .with_software_timeout(SoftwareTimeout::Transaction(Duration::from_millis(20))),
    )
    .unwrap()
    .with_sda(peripherals.GPIO39)
    .with_scl(peripherals.GPIO40);
    let i2c1 = I2c::new(
        peripherals.I2C1,
        I2cConfig::default()
            .with_frequency(Rate::from_khz(400))
            .with_software_timeout(SoftwareTimeout::Transaction(Duration::from_millis(20))),
    )
    .unwrap()
    .with_sda(peripherals.GPIO8)
    .with_scl(peripherals.GPIO9);
    let mut i2c0 = BlockingAsyncI2c(i2c0);
    let mut i2c1 = BlockingAsyncI2c(i2c1);
    let observed = embassy_futures::block_on(async {
        HardwareDiscoveryV1 {
            u10_fusb: fusb_id(&mut i2c0).await,
            u10_husb311: husb_id(&mut i2c0).await,
            u11_fusb: fusb_id(&mut i2c1).await,
            u17_ina226: ina_id(&mut i2c1).await,
        }
    });
    let state = observed.classify();
    esp_println::println!(
        "PROBE_I2C_DONE {} {} {} {}",
        observed.u10_fusb.positive(),
        observed.u11_fusb.positive(),
        observed.u17_ina226.positive(),
        observed.u10_husb311.positive()
    );
    let mut body = heapless::String::<768>::new();
    let _ = write!(
        body,
        "{{\"boardTopologyProbe\":true,\"hardware\":{{\"schema\":1,\"compiledProfile\":null,\"discovery\":{{\"state\":\"{}\",\"detectedProfile\":",
        state.as_str(),
    );
    match state.detected_profile() {
        Some(profile) => {
            let _ = write!(body, "\"{}\"", profile.as_str());
        }
        None => {
            let _ = body.push_str("null");
        }
    }
    let _ = body.push_str(",\"evidence\":[");
    for (index, item) in observed.evidence().iter().enumerate() {
        if index > 0 {
            let _ = body.push(',');
        }
        let _ = write!(
            body,
            "{{\"location\":\"{}\",\"address\":\"0x{:02x}\",\"result\":\"{}\",\"stableReads\":{}}}",
            item.location,
            item.address_7bit,
            item.result.as_str(),
            item.stable_reads
        );
    }
    let _ = body.push_str(
        "]},\"compatibility\":\"not_verified\",\"hardwareCapabilities\":{},\"firmwareCapabilities\":{\"safeDiagnostics\":true}}",
    );
    loop {
        let _ = usb.write(body.as_bytes());
        let _ = usb.write(b"\n");
        let _ = usb.flush_tx();
        delay.delay_millis(100);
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

/// Read one 16-bit HUSB311 register pair, low byte first.
async fn husb_u16<I2C: AsyncI2c>(i2c: &mut I2C, register: u8) -> Result<u16, I2C::Error> {
    let mut bytes = [0u8; 2];
    i2c.write_read(HUSB311_ADDRESS_7BIT, &[register], &mut bytes)
        .await?;
    Ok(u16::from_le_bytes(bytes))
}

async fn husb_identity<I2C: AsyncI2c>(i2c: &mut I2C) -> Result<(u16, u16), I2C::Error> {
    let vendor = husb_u16(i2c, HUSB311_VENDOR_ID_REGISTER).await?;
    let product = husb_u16(i2c, HUSB311_PRODUCT_ID_REGISTER).await?;
    Ok((vendor, product))
}

async fn husb_id<I2C: AsyncI2c>(i2c: &mut I2C) -> Husb311Evidence {
    let first = husb_identity(i2c).await.ok();
    let second = husb_identity(i2c).await.ok();
    let acknowledged = first.is_some() && second.is_some();
    let identity = second.or(first);
    Husb311Evidence {
        acknowledged,
        vendor_id: identity.map(|pair| pair.0),
        product_id: identity.map(|pair| pair.1),
        stable_reads: if acknowledged && first == second {
            2
        } else {
            0
        },
    }
}
