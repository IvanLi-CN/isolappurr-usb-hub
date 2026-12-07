use embedded_hal_async::i2c::I2c;
use fusb302::Fusb302;
use isolapurr_firmware_core::hardware_discovery::{
    Fusb302Evidence, HUSB311_ADDRESS_7BIT, HUSB311_PRODUCT_ID_REGISTER, HUSB311_VENDOR_ID_REGISTER,
    HardwareDiscoveryV1, Husb311Evidence, INA226_U17_ADDRESS_7BIT, Ina226Evidence,
};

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

/// Read one 16-bit HUSB311 register pair, low byte first.
async fn read_husb311_u16<I2C>(i2c: &mut I2C, register: u8) -> Result<u16, I2C::Error>
where
    I2C: I2c,
{
    let mut bytes = [0u8; 2];
    i2c.write_read(HUSB311_ADDRESS_7BIT, &[register], &mut bytes)
        .await?;
    Ok(u16::from_le_bytes(bytes))
}

/// Read the complete identity pair at one fixed location.
async fn read_husb311_identity<I2C>(i2c: &mut I2C) -> Result<(u16, u16), I2C::Error>
where
    I2C: I2c,
{
    let vendor = read_husb311_u16(i2c, HUSB311_VENDOR_ID_REGISTER).await?;
    let product = read_husb311_u16(i2c, HUSB311_PRODUCT_ID_REGISTER).await?;
    Ok((vendor, product))
}

/// Probe the fixed HUSB311 input TCPC location.
///
/// Only the complete identity register pair is used. The `VENDOR_ID` low byte
/// is `0x99`, so any single-byte or high-nibble test would name this part as a
/// FUSB302B.
pub async fn probe_husb311<I2C>(i2c: &mut I2C) -> Husb311Evidence
where
    I2C: I2c,
{
    let first = read_husb311_identity(i2c).await.ok();
    let second = read_husb311_identity(i2c).await.ok();
    let acknowledged = first.is_some() && second.is_some();
    let stable_reads = if first.is_some() && first == second {
        2
    } else {
        0
    };
    let identity = second.or(first);
    Husb311Evidence {
        acknowledged,
        vendor_id: identity.map(|pair| pair.0),
        product_id: identity.map(|pair| pair.1),
        stable_reads,
    }
}

/// Read only the four fixed positive vectors required by HardwareDiscoveryV1.
pub async fn probe_topology<I2C0, I2C1>(i2c0: &mut I2C0, i2c1: &mut I2C1) -> HardwareDiscoveryV1
where
    I2C0: I2c,
    I2C1: I2c,
{
    HardwareDiscoveryV1 {
        u10_fusb: probe_fusb(i2c0).await,
        u10_husb311: probe_husb311(i2c0).await,
        u11_fusb: probe_fusb(i2c1).await,
        u17_ina226: probe_ina226(i2c1).await,
    }
}
