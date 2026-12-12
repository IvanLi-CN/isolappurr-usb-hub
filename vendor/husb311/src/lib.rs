#![no_std]
#![deny(missing_docs)]
#![doc = include_str!("../README.md")]

//! Register-level driver for the Hynetek HUSB311 USB Type-C Power Delivery port controller.
//!
//! This crate owns only port-controller configuration, status, interrupts, and packet transport.
//! It deliberately does not implement USB Power Delivery policy or contract negotiation: the
//! attached power-delivery manager decides which messages to send and when.
//!
//! The HUSB311 register map follows the USB Type-C Port Controller Interface: a standard register
//! block from `0x00` to `0x6f` with a vendor-defined block above `0x80`. Registers in the vendor
//! block are never touched except for the documented soft reset.

mod driver;
mod error;
pub mod registers;
mod types;

pub use driver::Husb311;
pub use error::{Error, PacketError, ReceiveError};
pub use registers::{CcPull, Command, DataRole, FrameType, PdRevision, PowerRole, RpLevel};
pub use types::{
    Alert, AlertMasks, CcObservation, CcStatus, ConnectResult, FaultStatus, Identity,
    MessageHeaderInfo, PdPacket, PowerStatus, PowerStatusMask, ReceiveSopMask, RetryCount,
    RoleControl, TransmitResult,
};

/// Default 7-bit I2C address of the HUSB311.
pub const DEFAULT_ADDRESS: u8 = 0x4e;

/// Vendor ID every HUSB311 returns in its 16-bit `VENDOR_ID` register pair.
pub const VENDOR_ID: u16 = 0x2e99;

/// Product ID every HUSB311 returns in its 16-bit `PRODUCT_ID` register pair.
pub const PRODUCT_ID: u16 = 0x0311;

/// Largest USB PD packet payload the HUSB311 buffer accepts, in bytes.
///
/// The buffer holds seven 32-bit data objects.
pub const MAX_PD_PAYLOAD_BYTES: usize = 28;

/// Largest number of 32-bit data objects one HUSB311 packet carries.
pub const MAX_DATA_OBJECTS: usize = 7;

/// Lowest address of the vendor-defined register block.
///
/// Registers at and above this address are not part of the port-controller interface. The driver
/// touches exactly one of them, [`registers::Register::SoftReset`], and nothing else.
pub const VENDOR_REGISTER_BASE: u8 = 0x80;
