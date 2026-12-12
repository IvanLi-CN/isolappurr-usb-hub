use embedded_hal_async::i2c::I2c;
use fusb302::Fusb302;
use husb311::Husb311;
use isolapurr_firmware_core::hardware_discovery::{
    Fusb302Evidence, HardwareDiscoveryV1, Husb311Evidence, INA226_U17_ADDRESS_7BIT, Ina226Evidence,
};

/// The typed HUSB311 driver and the discovery contract must name one identity.
const _: () = assert!(husb311::VENDOR_ID == Husb311Evidence::VENDOR_ID);
const _: () = assert!(husb311::PRODUCT_ID == Husb311Evidence::PRODUCT_ID);

/// Probe a fixed FUSB302 location without scanning or changing device state.
pub async fn probe_fusb<I2C>(i2c: &mut I2C) -> Fusb302Evidence
where
    I2C: I2c,
{
    let mut device = Fusb302::new(&mut *i2c);
    let first = device.device_id().await.ok().map(|id| id.bits());
    let second = device.device_id().await.ok().map(|id| id.bits());
    let acknowledged = first.is_some() && second.is_some();
    let stable_reads = if first.is_some() && first == second {
        2
    } else {
        0
    };
    Fusb302Evidence {
        acknowledged,
        family_id: second.or(first),
        stable_reads,
    }
}

/// Probe INA226 manufacturer and die IDs at the documented U17 address.
pub async fn probe_ina226<I2C>(i2c: &mut I2C) -> Ina226Evidence
where
    I2C: I2c,
{
    let mut device = ina226::INA226::new(&mut *i2c, INA226_U17_ADDRESS_7BIT);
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
    let stable_reads = if first.is_some() && first == second {
        2
    } else {
        0
    };
    Ina226Evidence {
        acknowledged,
        manufacturer_id: second.or(first).map(|ids| ids.0),
        die_id: second.or(first).map(|ids| ids.1),
        stable_reads,
    }
}

/// Probe the fixed HUSB311 input TCPC location with the typed driver.
///
/// The driver reads the complete identity register pair. The `VENDOR_ID` low
/// byte is `0x99`, so a single-byte or high-nibble test would name this part
/// as a FUSB302B.
pub async fn probe_husb311<I2C>(i2c: &mut I2C) -> Husb311Evidence
where
    I2C: I2c,
{
    let mut controller = Husb311::new(&mut *i2c);
    let first = controller.identity().await.ok();
    let second = controller.identity().await.ok();
    let acknowledged = first.is_some() && second.is_some();
    let stable_reads = if first.is_some() && first == second {
        2
    } else {
        0
    };
    let identity = second.or(first);
    Husb311Evidence {
        acknowledged,
        vendor_id: identity.map(|ids| ids.vendor_id),
        product_id: identity.map(|ids| ids.product_id),
        stable_reads,
    }
}

/// Read only the four fixed positive vectors required by HardwareDiscoveryV1.
///
/// U17 is the one location whose bus depends on the board: `tps-sw` wires the
/// INA226 onto the system bus (`I2C1`) while `tps-fusb` and `tps-husb` place it
/// on `I2C0`. The probe reads the bus its own population is wired to, because a
/// read on the other bus can only ever report a populated location as absent.
pub async fn probe_topology<I2C0, I2C1>(i2c0: &mut I2C0, i2c1: &mut I2C1) -> HardwareDiscoveryV1
where
    I2C0: I2c,
    I2C1: I2c,
{
    #[cfg(feature = "board_tps_sw")]
    let u17_ina226 = probe_ina226(i2c1).await;
    #[cfg(not(feature = "board_tps_sw"))]
    let u17_ina226 = probe_ina226(i2c0).await;
    HardwareDiscoveryV1 {
        u10_fusb: probe_fusb(i2c0).await,
        u10_husb311: probe_husb311(i2c0).await,
        u11_fusb: probe_fusb(i2c1).await,
        u17_ina226,
    }
}
