use embedded_hal::i2c::{ErrorKind, ErrorType};
use embedded_hal_async::i2c::{I2c, Operation};
use isolapurr_firmware_core::hardware_discovery::{FUSB302_ADDRESS_7BIT, HUSB311_ADDRESS_7BIT};

use crate::telemetry::hardware::{INA226_U13_ADDR_7BIT, INA226_U17_ADDR_7BIT};

use super::SW2303_ADDR_7BIT;
use super::TPS55288_ADDR_7BIT;

pub const FUSB302_ADDR_7BIT: u8 = fusb302::DEFAULT_ADDRESS;
/// 7-bit address of the HUSB311 input TCPC (`tps-husb` U10), owned by its driver.
pub const HUSB311_ADDR_7BIT: u8 = husb311::DEFAULT_ADDRESS;

/// The discovery contract and the FUSB302 driver must name one address.
const _: () = assert!(FUSB302_ADDR_7BIT == FUSB302_ADDRESS_7BIT);
/// The discovery contract and the HUSB311 driver must name one address.
const _: () = assert!(HUSB311_ADDR_7BIT == HUSB311_ADDRESS_7BIT);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PdI2cAddr {
    Sw2303,
    Fusb302,
    /// Input sink TCPC populated by the `tps-husb` board.
    Husb311,
}

impl PdI2cAddr {
    pub const fn as_7bit(self) -> u8 {
        match self {
            Self::Sw2303 => SW2303_ADDR_7BIT,
            Self::Fusb302 => FUSB302_ADDR_7BIT,
            Self::Husb311 => HUSB311_ADDR_7BIT,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum I2cAllowlistError<E> {
    NotAllowedAddress(u8),
    Bus(E),
}

impl<E> embedded_hal::i2c::Error for I2cAllowlistError<E>
where
    E: embedded_hal::i2c::Error,
{
    fn kind(&self) -> ErrorKind {
        match self {
            Self::NotAllowedAddress(_) => ErrorKind::Other,
            Self::Bus(e) => e.kind(),
        }
    }
}

pub struct I2cAllowlist<I2C> {
    inner: I2C,
}

fn ensure_allowed_address<E>(address: u8) -> Result<(), I2cAllowlistError<E>> {
    // U17 is populated on this bus by `tps-fusb` and `tps-husb`, so profile
    // discovery must be able to read its identity here. Only the read-only
    // discovery probe uses these two INA226 addresses on I2C0.
    if address == SW2303_ADDR_7BIT
        || address == FUSB302_ADDR_7BIT
        || address == HUSB311_ADDR_7BIT
        || address == TPS55288_ADDR_7BIT
        || address == INA226_U17_ADDR_7BIT
        || address == INA226_U13_ADDR_7BIT
    {
        Ok(())
    } else {
        Err(I2cAllowlistError::NotAllowedAddress(address))
    }
}

impl<I2C> I2cAllowlist<I2C> {
    pub const fn new(inner: I2C) -> Self {
        Self { inner }
    }

    pub fn into_inner(self) -> I2C {
        self.inner
    }

    pub fn inner_mut(&mut self) -> &mut I2C {
        &mut self.inner
    }
}

impl<I2C> ErrorType for I2cAllowlist<I2C>
where
    I2C: ErrorType,
    I2C::Error: embedded_hal::i2c::Error,
{
    type Error = I2cAllowlistError<I2C::Error>;
}

impl<I2C> I2c for I2cAllowlist<I2C>
where
    I2C: I2c,
    I2C::Error: embedded_hal::i2c::Error,
{
    async fn transaction(
        &mut self,
        address: u8,
        operations: &mut [Operation<'_>],
    ) -> Result<(), Self::Error> {
        ensure_allowed_address::<I2C::Error>(address)?;
        self.inner
            .transaction(address, operations)
            .await
            .map_err(I2cAllowlistError::Bus)
    }
}
