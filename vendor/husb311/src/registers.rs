//! HUSB311 register names and strongly typed port-controller controls.
//!
//! The register map follows the USB Type-C Port Controller Interface. Addresses below
//! [`crate::VENDOR_REGISTER_BASE`] are the standard port-controller block; the driver reads and
//! writes only that block, except for [`Register::SoftReset`].
//!
//! Registers this driver does not configure are still named in [`Register`] so the map stays
//! as complete as the documentation allows: `FAULT_CONTROL`, `POWER_CONTROL`, the read-only
//! capability registers, and the vendor-defined block above [`crate::VENDOR_REGISTER_BASE`].
//! The two transport windows are named by their first register only, since their remaining
//! entries are byte positions in one message header and seven data objects.

/// HUSB311 register address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Register {
    /// 16-bit vendor identity, low byte first.
    VendorId = 0x00,
    /// 16-bit product identity, low byte first.
    ProductId = 0x02,
    /// 16-bit device identity, low byte first.
    DeviceId = 0x04,
    /// USB Type-C specification revision.
    UsbTypeCRev = 0x06,
    /// USB PD interface version.
    UsbPdRevVer = 0x08,
    /// USB PD revision.
    UsbPdRev = 0x09,
    /// USB PD interface revision, low byte first.
    PdInterfaceRev = 0x0a,
    /// USB PD interface revision counter.
    PdIfRev = 0x0b,
    /// Alert flags, low byte.
    AlertL = 0x10,
    /// Alert flags, high byte.
    AlertH = 0x11,
    /// Alert mask, low byte.
    AlertMaskL = 0x12,
    /// Alert mask, high byte.
    AlertMaskH = 0x13,
    /// Power-status interrupt mask.
    PowerStatusMask = 0x14,
    /// Fault-status interrupt mask.
    FaultStatusMask = 0x15,
    /// Standard output configuration.
    ConfigStandardOutput = 0x18,
    /// Port-controller control.
    TcpcControl = 0x19,
    /// CC role and pull control.
    RoleControl = 0x1a,
    /// Fault detection control.
    FaultControl = 0x1b,
    /// Power detection control.
    PowerControl = 0x1c,
    /// CC status.
    CcStatus = 0x1d,
    /// Power status.
    PowerStatus = 0x1e,
    /// Fault status.
    FaultStatus = 0x1f,
    /// Command register.
    Command = 0x23,
    /// Device capabilities 1, low byte.
    DeviceCapabilities1L = 0x24,
    /// Device capabilities 1, high byte.
    DeviceCapabilities1H = 0x25,
    /// Device capabilities 2, low byte.
    DeviceCapabilities2L = 0x26,
    /// Device capabilities 2, high byte.
    DeviceCapabilities2H = 0x27,
    /// Standard input capabilities.
    StandardInputCapabilities = 0x28,
    /// Standard output capabilities.
    StandardOutputCapabilities = 0x29,
    /// Message header values for transmitted messages.
    MessageHeaderInfo = 0x2e,
    /// Receive detector enables.
    ReceiveDetect = 0x2f,
    /// Number of bytes held in the receive buffer.
    RxByteCount = 0x30,
    /// Frame type of the buffered received message.
    RxBufFrameType = 0x31,
    /// First received message-header byte.
    RxBufByte0 = 0x32,
    /// First received data-object byte.
    RxBufByte2 = 0x34,
    /// Transmit frame type and retry count; writing this register starts transmission.
    TxBufFrameType = 0x50,
    /// Number of bytes to transmit.
    TxByteCount = 0x51,
    /// First transmitted message-header byte.
    TxBufByte0 = 0x52,
    /// First transmitted data-object byte.
    TxBufByte2 = 0x54,
    /// Vendor-area soft reset; writing [`SOFT_RESET_ASSERT`] restarts the controller.
    SoftReset = 0xa0,
}

impl Register {
    /// Return the register's I2C address.
    pub const fn address(self) -> u8 {
        self as u8
    }
}

/// Termination this port presents on one CC pin, as written to `ROLE_CONTROL`.
///
/// `ROLE_CONTROL` encodes `01b` as Rp, `10b` as Rd, and `11b` as Open. The `00b` encoding is
/// reserved, so it is deliberately not representable here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum CcPull {
    /// Rp, the pull-up a source presents.
    Rp,
    /// Rd, the pull-down a sink presents.
    Rd,
    /// Open, with no termination applied.
    Open,
}

impl CcPull {
    /// Return the two-bit register encoding.
    pub const fn bits(self) -> u8 {
        match self {
            Self::Rp => 0b01,
            Self::Rd => 0b10,
            Self::Open => 0b11,
        }
    }
}

/// Source current advertised by the Rp pull-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum RpLevel {
    /// Default USB current.
    UsbDefault,
    /// 1.5 A.
    OnePointFiveAmp,
    /// 3.0 A.
    ThreeAmp,
}

impl RpLevel {
    /// Return the two-bit register encoding.
    pub const fn bits(self) -> u8 {
        match self {
            Self::UsbDefault => 0b00,
            Self::OnePointFiveAmp => 0b01,
            Self::ThreeAmp => 0b10,
        }
    }
}

/// USB PD power role carried by transmitted messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum PowerRole {
    /// Sink.
    Sink,
    /// Source.
    Source,
}

impl PowerRole {
    /// Return the one-bit register encoding.
    pub const fn bits(self) -> u8 {
        match self {
            Self::Sink => 0,
            Self::Source => 1,
        }
    }
}

/// USB PD data role carried by transmitted messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum DataRole {
    /// Upstream-facing port.
    Ufp,
    /// Downstream-facing port.
    Dfp,
}

impl DataRole {
    /// Return the one-bit register encoding.
    pub const fn bits(self) -> u8 {
        match self {
            Self::Ufp => 0,
            Self::Dfp => 1,
        }
    }
}

/// USB PD revision the controller places in hardware-generated headers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum PdRevision {
    /// Revision 2.0.
    Rev20,
    /// Revision 3.0, the encoding a Power Delivery 3.1 message needs.
    Rev30,
}

impl PdRevision {
    /// Return the two-bit register encoding at bits 2:1.
    pub const fn bits(self) -> u8 {
        match self {
            Self::Rev20 => 0b01,
            Self::Rev30 => 0b10,
        }
    }
}

/// Frame type carried by a transmitted or received message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum FrameType {
    /// SOP.
    Sop,
    /// SOP'.
    SopPrime,
    /// SOP''.
    SopDoublePrime,
    /// SOP' Debug.
    SopPrimeDebug,
    /// SOP'' Debug.
    SopDoublePrimeDebug,
    /// Hard Reset.
    HardReset,
    /// Cable Reset.
    CableReset,
}

impl FrameType {
    /// Return the three-bit register encoding.
    pub const fn bits(self) -> u8 {
        match self {
            Self::Sop => 0,
            Self::SopPrime => 1,
            Self::SopDoublePrime => 2,
            Self::SopPrimeDebug => 3,
            Self::SopDoublePrimeDebug => 4,
            Self::HardReset => 5,
            Self::CableReset => 6,
        }
    }

    /// Decode a three-bit register field.
    pub const fn from_bits(bits: u8) -> Option<Self> {
        match bits & 0b111 {
            0 => Some(Self::Sop),
            1 => Some(Self::SopPrime),
            2 => Some(Self::SopDoublePrime),
            3 => Some(Self::SopPrimeDebug),
            4 => Some(Self::SopDoublePrimeDebug),
            5 => Some(Self::HardReset),
            6 => Some(Self::CableReset),
            _ => None,
        }
    }
}

/// Command written to [`Register::Command`].
///
/// The controller accepts exactly these four values and ignores every other write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum Command {
    /// Ask the controller to run connection detection again.
    Look4Connection = 0x99,
    /// Read one more message from the receive buffer after a buffer-full alert.
    RxOneMore = 0xaa,
    /// Reset the transmit buffer pointers.
    ResetTransmitBuffer = 0xdd,
    /// Reset the receive buffer pointers.
    ResetReceiverBuffer = 0xee,
}

impl Command {
    /// Return the command byte.
    pub const fn bits(self) -> u8 {
        self as u8
    }
}

pub(crate) const ALERT_CC_STATUS: u16 = 1 << 0;
pub(crate) const ALERT_POWER_STATUS: u16 = 1 << 1;
pub(crate) const ALERT_RX_SOP_MSG_STATUS: u16 = 1 << 2;
pub(crate) const ALERT_RX_HARD_RESET: u16 = 1 << 3;
// HUSB311 ALERTL layout (datasheet Table 7): bit 6 is a successful transmit,
// bit 5 a discarded one, bit 4 a failed one. This differs from the generic
// TCPC ordering used by Linux `tcpci.h`.
pub(crate) const ALERT_TX_SUCCESS: u16 = 1 << 6;
pub(crate) const ALERT_TX_DISCARD: u16 = 1 << 5;
pub(crate) const ALERT_TX_FAIL: u16 = 1 << 4;
// Bit 7 of `ALERTL` and bit 0 of `ALERTH` are reserved, and the documentation marks both
// voltage-alarm mask bits not supported, so no voltage alarm is modelled.
pub(crate) const ALERT_FAULT: u16 = 1 << 9;
pub(crate) const ALERT_RX_BUF_OVERFLOW: u16 = 1 << 10;
pub(crate) const ALERT_TRANSMIT_RESULT: u16 = ALERT_TX_FAIL | ALERT_TX_DISCARD | ALERT_TX_SUCCESS;

pub(crate) const CC_STATUS_CC1_MASK: u8 = 0b11;
pub(crate) const CC_STATUS_CC2_MASK: u8 = 0b11 << 2;
pub(crate) const CC_STATUS_CONNECT_RESULT: u8 = 1 << 4;
pub(crate) const CC_STATUS_LOOK4CONNECTION: u8 = 1 << 5;

// `POWER_STATUS` bit 0 (`SINK_VBUS`), bits 4 and 5 (`SRC_VBUS`, `SRC_NonDefault`), and bit 7
// (`DBG_ACC_CONNECT`) are documented as not supported, so they are not modelled.
pub(crate) const POWER_STATUS_VBUS_PRESENT: u8 = 1 << 2;
pub(crate) const POWER_STATUS_VBUS_PRESENT_DETC: u8 = 1 << 3;
pub(crate) const POWER_STATUS_TCPC_INITIAL: u8 = 1 << 6;

// Every `FAULT_STATUS` bit except `I2C_ERROR` is documented as not supported.
pub(crate) const FAULT_STATUS_I2C_ERROR: u8 = 1 << 0;

pub(crate) const ROLE_CONTROL_RP_LEVEL_MASK: u8 = 0b11 << 4;
pub(crate) const ROLE_CONTROL_DUAL_ROLE: u8 = 1 << 6;

pub(crate) const TCPC_CONTROL_PLUG_ORIENTATION: u8 = 1 << 0;
pub(crate) const TCPC_CONTROL_BIST_TEST_MODE: u8 = 1 << 1;

pub(crate) const MESSAGE_HEADER_INFO_POWER_ROLE: u8 = 1 << 0;
pub(crate) const MESSAGE_HEADER_INFO_SPEC_REV_MASK: u8 = 0b11 << 1;
pub(crate) const MESSAGE_HEADER_INFO_DATA_ROLE: u8 = 1 << 3;
pub(crate) const MESSAGE_HEADER_INFO_CABLE_PLUG: u8 = 1 << 4;

pub(crate) const RECEIVE_DETECT_SOP: u8 = 1 << 0;
pub(crate) const RECEIVE_DETECT_SOP_PRIME: u8 = 1 << 1;
pub(crate) const RECEIVE_DETECT_SOP_DOUBLE_PRIME: u8 = 1 << 2;
pub(crate) const RECEIVE_DETECT_SOP_PRIME_DEBUG: u8 = 1 << 3;
pub(crate) const RECEIVE_DETECT_SOP_DOUBLE_PRIME_DEBUG: u8 = 1 << 4;
pub(crate) const RECEIVE_DETECT_HARD_RESET: u8 = 1 << 5;
pub(crate) const RECEIVE_DETECT_CABLE_RESET: u8 = 1 << 6;

pub(crate) const TX_FRAME_TYPE_FRAME_MASK: u8 = 0b111;
pub(crate) const TX_FRAME_TYPE_RETRY_MASK: u8 = 0b11 << 4;
pub(crate) const TX_FRAME_TYPE_RETRY_SHIFT: u8 = 4;

/// Value written to [`Register::SoftReset`] to restart the controller.
pub const SOFT_RESET_ASSERT: u8 = 0x01;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_addresses_match_the_standard_port_controller_block() {
        assert_eq!(Register::VendorId.address(), 0x00);
        assert_eq!(Register::ProductId.address(), 0x02);
        assert_eq!(Register::DeviceId.address(), 0x04);
        assert_eq!(Register::AlertL.address(), 0x10);
        assert_eq!(Register::RoleControl.address(), 0x1a);
        assert_eq!(Register::CcStatus.address(), 0x1d);
        assert_eq!(Register::PowerStatus.address(), 0x1e);
        assert_eq!(Register::Command.address(), 0x23);
        assert_eq!(Register::MessageHeaderInfo.address(), 0x2e);
        assert_eq!(Register::ReceiveDetect.address(), 0x2f);
        assert_eq!(Register::RxByteCount.address(), 0x30);
        assert_eq!(Register::TxBufFrameType.address(), 0x50);
        assert_eq!(Register::TxByteCount.address(), 0x51);
    }

    #[test]
    fn the_buffered_transport_spans_exactly_the_documented_address_range() {
        // Receive: frame type, message header, then seven 32-bit data objects.
        assert_eq!(Register::RxBufFrameType.address(), 0x31);
        assert_eq!(Register::RxBufByte0.address(), 0x32);
        assert_eq!(Register::RxBufByte2.address(), 0x34);
        assert_eq!(Register::RxBufByte2.address() as usize + 28 - 1, 0x4f);

        // Transmit: byte count, message header, then seven 32-bit data objects.
        assert_eq!(Register::TxByteCount.address(), 0x51);
        assert_eq!(Register::TxBufByte0.address(), 0x52);
        assert_eq!(Register::TxBufByte2.address(), 0x54);
        assert_eq!(Register::TxBufByte2.address() as usize + 28 - 1, 0x6f);
    }

    #[test]
    fn cc_pull_encodings_match_the_role_control_register() {
        assert_eq!(CcPull::Rp.bits(), 0b01);
        assert_eq!(CcPull::Rd.bits(), 0b10);
        assert_eq!(CcPull::Open.bits(), 0b11);
        // `00b` is reserved: no pull value may encode it.
        for pull in [CcPull::Rp, CcPull::Rd, CcPull::Open] {
            assert_ne!(pull.bits(), 0b00);
        }
    }

    #[test]
    fn command_bytes_are_the_four_accepted_values() {
        assert_eq!(Command::Look4Connection.bits(), 0x99);
        assert_eq!(Command::RxOneMore.bits(), 0xaa);
        assert_eq!(Command::ResetTransmitBuffer.bits(), 0xdd);
        assert_eq!(Command::ResetReceiverBuffer.bits(), 0xee);
    }

    #[test]
    fn frame_types_decode_and_reject_unknown_values() {
        for frame in [
            FrameType::Sop,
            FrameType::SopPrime,
            FrameType::SopDoublePrime,
            FrameType::SopPrimeDebug,
            FrameType::SopDoublePrimeDebug,
            FrameType::HardReset,
            FrameType::CableReset,
        ] {
            assert_eq!(FrameType::from_bits(frame.bits()), Some(frame));
        }
        assert_eq!(FrameType::from_bits(7), None);
    }

    #[test]
    fn every_standard_register_stays_below_the_vendor_block() {
        for register in [
            Register::VendorId,
            Register::AlertL,
            Register::CcStatus,
            Register::RxBufByte0,
            Register::RxBufByte2,
            Register::TxBufFrameType,
            Register::TxBufByte2,
        ] {
            assert!(register.address() < crate::VENDOR_REGISTER_BASE);
        }
        assert!(Register::SoftReset.address() >= crate::VENDOR_REGISTER_BASE);
    }
}
