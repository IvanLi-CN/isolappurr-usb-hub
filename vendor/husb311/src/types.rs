//! Public identity, status, configuration, and transport types.

use crate::{
    MAX_PD_PAYLOAD_BYTES, VENDOR_ID,
    error::PacketError,
    registers::{
        ALERT_CC_STATUS, ALERT_FAULT, ALERT_POWER_STATUS, ALERT_RX_BUF_OVERFLOW,
        ALERT_RX_HARD_RESET, ALERT_RX_SOP_MSG_STATUS, ALERT_TX_DISCARD, ALERT_TX_FAIL,
        ALERT_TX_SUCCESS, CC_STATUS_CC1_MASK, CC_STATUS_CC2_MASK, CC_STATUS_CONNECT_RESULT,
        CC_STATUS_LOOK4CONNECTION, CcPull, DataRole, FAULT_STATUS_I2C_ERROR, FrameType,
        MESSAGE_HEADER_INFO_CABLE_PLUG, MESSAGE_HEADER_INFO_DATA_ROLE,
        MESSAGE_HEADER_INFO_POWER_ROLE, MESSAGE_HEADER_INFO_SPEC_REV_MASK,
        POWER_STATUS_TCPC_INITIAL, POWER_STATUS_VBUS_PRESENT, POWER_STATUS_VBUS_PRESENT_DETC,
        PdRevision, PowerRole, RECEIVE_DETECT_CABLE_RESET, RECEIVE_DETECT_HARD_RESET,
        RECEIVE_DETECT_SOP, RECEIVE_DETECT_SOP_DOUBLE_PRIME, RECEIVE_DETECT_SOP_DOUBLE_PRIME_DEBUG,
        RECEIVE_DETECT_SOP_PRIME, RECEIVE_DETECT_SOP_PRIME_DEBUG, ROLE_CONTROL_DUAL_ROLE,
        ROLE_CONTROL_RP_LEVEL_MASK, RpLevel,
    },
};

/// The three 16-bit identity registers of a HUSB311.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Identity {
    /// `VENDOR_ID` as one 16-bit value.
    pub vendor_id: u16,
    /// `PRODUCT_ID` as one 16-bit value.
    pub product_id: u16,
    /// `DEVICE_ID` as one 16-bit value.
    pub device_id: u16,
}

impl Identity {
    /// Report whether both identity registers match the Hynetek HUSB311.
    ///
    /// The pair is compared as a whole. A single byte of [`crate::VENDOR_ID`] is `0x99`, whose
    /// high nibble `0x9` also appears in unrelated Type-C PHY families, so a nibble test alone
    /// misidentifies the part.
    pub const fn is_husb311(self) -> bool {
        self.vendor_id == VENDOR_ID && self.product_id == crate::PRODUCT_ID
    }
}

/// Alert flags the controller raises in the two `ALERT` registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Alert(u16);

impl Alert {
    /// No alert flags.
    pub const NONE: Self = Self(0);
    /// Every flag the controller can raise.
    pub const ALL: Self = Self(ALL_ALERT_BITS);
    /// CC status changed.
    pub const CC_STATUS: Self = Self(ALERT_CC_STATUS);
    /// Power status changed.
    pub const POWER_STATUS: Self = Self(ALERT_POWER_STATUS);
    /// A message was received.
    pub const RX_SOP_MESSAGE: Self = Self(ALERT_RX_SOP_MSG_STATUS);
    /// A Hard Reset was received.
    pub const RX_HARD_RESET: Self = Self(ALERT_RX_HARD_RESET);
    /// Transmission failed.
    pub const TX_FAILED: Self = Self(ALERT_TX_FAIL);
    /// Transmission was discarded.
    pub const TX_DISCARDED: Self = Self(ALERT_TX_DISCARD);
    /// Transmission succeeded.
    pub const TX_SUCCEEDED: Self = Self(ALERT_TX_SUCCESS);
    /// A fault was latched.
    pub const FAULT: Self = Self(ALERT_FAULT);
    /// The receive buffer overflowed.
    pub const RX_BUFFER_OVERFLOW: Self = Self(ALERT_RX_BUF_OVERFLOW);

    /// Construct a flag set from raw register bits.
    pub const fn from_bits(bits: u16) -> Self {
        Self(bits & ALL_ALERT_BITS)
    }

    /// Return the raw flag bits.
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Report whether no flag is set.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Report whether every flag in `other` is set.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Report whether any flag in `other` is set.
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// Return the union of two flag sets.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Report whether a received message is pending.
    pub const fn has_received_message(self) -> bool {
        self.intersects(Self(ALERT_RX_SOP_MSG_STATUS | ALERT_RX_BUF_OVERFLOW))
    }

    /// Report whether a transmit attempt has finished, successfully or not.
    pub const fn has_transmit_result(self) -> bool {
        self.intersects(Self(ALERT_TX_SUCCESS | ALERT_TX_FAIL | ALERT_TX_DISCARD))
    }
}

/// Alert-mask register value.
///
/// A set bit enables the corresponding [`Alert`] flag and lets it raise an interrupt on `INT_N`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct AlertMasks(u16);

impl AlertMasks {
    /// Mask every flag, so the controller raises no interrupt.
    pub const NONE: Self = Self(0);
    /// Enable every maskable flag.
    pub const ALL: Self = Self(ALL_ALERT_BITS);

    /// Construct a mask set from raw register bits.
    pub const fn from_bits(bits: u16) -> Self {
        Self(bits & ALL_ALERT_BITS)
    }

    /// Return the raw mask bits.
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Enable one alert flag.
    pub const fn with(self, alert: Alert) -> Self {
        Self(self.0 | alert.bits())
    }

    /// Disable one alert flag.
    pub const fn without(self, alert: Alert) -> Self {
        Self(self.0 & !alert.bits())
    }
}

/// Receive-detector enables written to the `RECEIVE_DETECT` register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ReceiveSopMask {
    /// Receive SOP messages.
    pub sop: bool,
    /// Receive SOP' messages.
    pub sop_prime: bool,
    /// Receive SOP'' messages.
    pub sop_double_prime: bool,
    /// Receive SOP' Debug messages.
    pub sop_prime_debug: bool,
    /// Receive SOP'' Debug messages.
    pub sop_double_prime_debug: bool,
    /// Receive Hard Reset signalling.
    pub hard_reset: bool,
    /// Receive Cable Reset signalling.
    pub cable_reset: bool,
}

impl ReceiveSopMask {
    /// Detect nothing.
    pub const NONE: Self = Self {
        sop: false,
        sop_prime: false,
        sop_double_prime: false,
        sop_prime_debug: false,
        sop_double_prime_debug: false,
        hard_reset: false,
        cable_reset: false,
    };

    /// Detect every frame type the controller can receive.
    pub const ALL: Self = Self {
        sop: true,
        sop_prime: true,
        sop_double_prime: true,
        sop_prime_debug: true,
        sop_double_prime_debug: true,
        hard_reset: true,
        cable_reset: true,
    };

    /// Detect cable-level traffic only: SOP', SOP'' and both Debug frames.
    pub const CABLE: Self = Self {
        sop: false,
        sop_prime: true,
        sop_double_prime: true,
        sop_prime_debug: true,
        sop_double_prime_debug: true,
        hard_reset: false,
        cable_reset: false,
    };

    /// Return the raw register bits.
    pub const fn bits(self) -> u8 {
        let mut bits = 0;
        if self.sop {
            bits |= RECEIVE_DETECT_SOP;
        }
        if self.sop_prime {
            bits |= RECEIVE_DETECT_SOP_PRIME;
        }
        if self.sop_double_prime {
            bits |= RECEIVE_DETECT_SOP_DOUBLE_PRIME;
        }
        if self.sop_prime_debug {
            bits |= RECEIVE_DETECT_SOP_PRIME_DEBUG;
        }
        if self.sop_double_prime_debug {
            bits |= RECEIVE_DETECT_SOP_DOUBLE_PRIME_DEBUG;
        }
        if self.hard_reset {
            bits |= RECEIVE_DETECT_HARD_RESET;
        }
        if self.cable_reset {
            bits |= RECEIVE_DETECT_CABLE_RESET;
        }
        bits
    }
}

/// Connection result reported by the controller's connect detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ConnectResult {
    /// The controller reports an `Rp` result.
    Rp,
    /// The controller reports an `Rd` result.
    Rd,
}

/// What one CC pin observed, decoded for the role this port presents on that pin.
///
/// The `CC_STATUS` field carries a different meaning per role: presenting Rp, a level reports the
/// partner's termination; presenting Rd, the same level reports the current the source advertises.
/// The value is meaningless while the pin is open or while the controller is still looking for a
/// connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum CcObservation {
    /// Nothing is attached on this pin.
    Open,
    /// Source role: the partner presents Ra.
    Ra,
    /// Source role: the partner presents Rd.
    Rd,
    /// Sink role: the source advertises default USB current.
    SinkDefault,
    /// Sink role: the source advertises 1.5 A.
    SinkOnePointFiveAmp,
    /// Sink role: the source advertises 3.0 A.
    SinkThreeAmp,
    /// The documentation or the current role gives this value no meaning.
    Reserved,
}

/// Decoded `CC_STATUS` register.
///
/// The per-pin fields are only meaningful for the pin the controller monitors, and only once
/// connection detection has finished: the documentation reports `00b` in both cases. Read
/// [`Self::look4connection_pending`] before trusting an observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct CcStatus {
    cc1: u8,
    cc2: u8,
    connect_result: ConnectResult,
    look4connection_pending: bool,
}

impl CcStatus {
    pub(crate) const fn from_register(value: u8) -> Self {
        Self {
            cc1: value & CC_STATUS_CC1_MASK,
            cc2: (value & CC_STATUS_CC2_MASK) >> 2,
            connect_result: if value & CC_STATUS_CONNECT_RESULT == 0 {
                ConnectResult::Rp
            } else {
                ConnectResult::Rd
            },
            look4connection_pending: value & CC_STATUS_LOOK4CONNECTION != 0,
        }
    }

    /// Decode what CC1 observed, given the pull this port presents on CC1.
    pub const fn cc1(self, pull: CcPull) -> CcObservation {
        observe(self.cc1, pull)
    }

    /// Which CC pin carries the cable, as the BMC transmitter must follow.
    ///
    /// `TCPC_CONTROL.PLUG_ORIENT` selects the monitored pin, so a frame sent
    /// with the wrong value never reaches the partner. A single attached pin
    /// decides the orientation; anything else is ambiguous and returns `None`.
    pub const fn plug_orientation(self) -> Option<bool> {
        match (self.cc1 != 0, self.cc2 != 0) {
            (true, false) => Some(false),
            (false, true) => Some(true),
            _ => None,
        }
    }

    /// Reassemble the raw `CC_STATUS` register value for diagnostics.
    pub const fn bits(self) -> u8 {
        let connect = if matches!(self.connect_result, ConnectResult::Rd) {
            CC_STATUS_CONNECT_RESULT
        } else {
            0
        };
        let look4 = if self.look4connection_pending {
            CC_STATUS_LOOK4CONNECTION
        } else {
            0
        };
        self.cc1 | (self.cc2 << 2) | connect | look4
    }

    /// Decode what CC2 observed, given the pull this port presents on CC2.
    pub const fn cc2(self, pull: CcPull) -> CcObservation {
        observe(self.cc2, pull)
    }

    /// Return the raw two-bit field for CC1.
    pub const fn cc1_bits(self) -> u8 {
        self.cc1
    }

    /// Return the raw two-bit field for CC2.
    pub const fn cc2_bits(self) -> u8 {
        self.cc2
    }

    /// Report the termination the controller says it is presenting.
    pub const fn connect_result(self) -> ConnectResult {
        self.connect_result
    }

    /// Report whether the controller is still running a connection-detection pass.
    pub const fn look4connection_pending(self) -> bool {
        self.look4connection_pending
    }
}

const fn observe(bits: u8, pull: CcPull) -> CcObservation {
    match (pull, bits & 0b11) {
        (CcPull::Rp, 0b00) | (CcPull::Rd, 0b00) => CcObservation::Open,
        (CcPull::Rp, 0b01) => CcObservation::Ra,
        (CcPull::Rp, 0b10) => CcObservation::Rd,
        (CcPull::Rd, 0b01) => CcObservation::SinkDefault,
        (CcPull::Rd, 0b10) => CcObservation::SinkOnePointFiveAmp,
        (CcPull::Rd, _) => CcObservation::SinkThreeAmp,
        (CcPull::Rp, _) | (CcPull::Open, _) => CcObservation::Reserved,
    }
}

/// Decoded `POWER_STATUS` register.
///
/// The documentation marks `SINK_VBUS`, `SRC_VBUS`, `SRC_NonDefault`, and `DBG_ACC_CONNECT` not
/// supported, so they are not exposed. The remaining bits describe the VBUS comparator and
/// initialization only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct PowerStatus(u8);

impl PowerStatus {
    pub(crate) const fn from_register(value: u8) -> Self {
        Self(value)
    }

    /// Return the raw register value.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Report whether the controller is still initializing.
    ///
    /// After a soft reset only the registers below `0x10` are guaranteed valid until this flag
    /// clears.
    pub const fn tcpc_initial(self) -> bool {
        self.0 & POWER_STATUS_TCPC_INITIAL != 0
    }

    /// Report the VBUS-present comparator output.
    pub const fn vbus_present(self) -> bool {
        self.0 & POWER_STATUS_VBUS_PRESENT != 0
    }

    /// Report whether the VBUS-present comparator is enabled.
    pub const fn vbus_present_detection_enabled(self) -> bool {
        self.0 & POWER_STATUS_VBUS_PRESENT_DETC != 0
    }
}

/// Decoded `FAULT_STATUS` register.
///
/// The documentation marks every fault bit except `I2C_ERROR` not supported, so only that one is
/// exposed. `POWER_CONTROL` reports the same for the discharge and VBUS-fault controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct FaultStatus(u8);

impl FaultStatus {
    pub(crate) const fn from_register(value: u8) -> Self {
        Self(value)
    }

    /// Return the raw register value.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Report an I2C communication error latched by the controller.
    pub const fn i2c_error(self) -> bool {
        self.0 & FAULT_STATUS_I2C_ERROR != 0
    }
}

/// Number of automatic retransmissions the controller attempts for one message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct RetryCount(u8);

impl RetryCount {
    /// Do not retransmit.
    pub const NONE: Self = Self(0);
    /// Retransmit up to three times, the largest value the register field holds.
    pub const MAX: Self = Self(0b11);

    /// Construct a retry count from raw register bits.
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & 0b11)
    }

    /// Return the two-bit register encoding.
    pub const fn bits(self) -> u8 {
        self.0
    }
}

/// Power-status changes that may raise an interrupt on `INT_N`.
///
/// A set bit enables the corresponding change; the bit positions mirror [`PowerStatus`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct PowerStatusMask(u8);

impl PowerStatusMask {
    /// Mask every power-status change.
    pub const NONE: Self = Self(0);
    /// VBUS presence changed.
    pub const VBUS_PRESENT: Self = Self(POWER_STATUS_VBUS_PRESENT);
    /// VBUS-present detection enable changed.
    pub const VBUS_PRESENT_DETECTION: Self = Self(POWER_STATUS_VBUS_PRESENT_DETC);
    /// Initialization completed.
    pub const TCPC_INITIAL: Self = Self(POWER_STATUS_TCPC_INITIAL);
    /// Enable every power-status change the documentation marks maskable.
    pub const ALL: Self = Self(
        POWER_STATUS_VBUS_PRESENT | POWER_STATUS_VBUS_PRESENT_DETC | POWER_STATUS_TCPC_INITIAL,
    );

    /// Construct a mask from raw register bits.
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & Self::ALL.0)
    }

    /// Return the raw mask bits.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Enable one power-status change.
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Disable one power-status change.
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

/// CC termination and pull configuration written to the `ROLE_CONTROL` register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct RoleControl {
    /// Termination presented on CC1.
    pub cc1: CcPull,
    /// Termination presented on CC2.
    pub cc2: CcPull,
    /// Source current advertised when a pull-up is presented.
    pub rp_level: RpLevel,
    /// Whether the port advertises dual-role support.
    pub dual_role: bool,
}

impl RoleControl {
    /// Present open CC on both pins, with no pull-up and no dual-role advertisement.
    pub const OPEN: Self = Self {
        cc1: CcPull::Open,
        cc2: CcPull::Open,
        rp_level: RpLevel::UsbDefault,
        dual_role: false,
    };

    /// Present `Rd` on both pins, the sink termination.
    pub const SINK: Self = Self {
        cc1: CcPull::Rd,
        cc2: CcPull::Rd,
        rp_level: RpLevel::UsbDefault,
        dual_role: false,
    };

    /// Present `Rp` on both pins at an explicit advertised current.
    pub const fn source(rp_level: RpLevel) -> Self {
        Self {
            cc1: CcPull::Rp,
            cc2: CcPull::Rp,
            rp_level,
            dual_role: false,
        }
    }

    /// Return the raw register bits.
    pub const fn bits(self) -> u8 {
        self.cc1.bits()
            | (self.cc2.bits() << 2)
            | ((self.rp_level.bits() << 4) & ROLE_CONTROL_RP_LEVEL_MASK)
            | if self.dual_role {
                ROLE_CONTROL_DUAL_ROLE
            } else {
                0
            }
    }
}

/// Message-header values the controller places in transmitted messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct MessageHeaderInfo {
    /// Power role carried by transmitted messages.
    pub power_role: PowerRole,
    /// Data role carried by transmitted messages.
    pub data_role: DataRole,
    /// Specification revision carried by hardware-generated headers.
    pub pd_revision: PdRevision,
    /// Whether transmitted messages are addressed to a cable plug.
    pub cable_plug: bool,
}

impl MessageHeaderInfo {
    /// Return the raw register bits.
    pub const fn bits(self) -> u8 {
        (self.power_role.bits() & MESSAGE_HEADER_INFO_POWER_ROLE)
            | ((self.pd_revision.bits() << 1) & MESSAGE_HEADER_INFO_SPEC_REV_MASK)
            | ((self.data_role.bits() << 3) & MESSAGE_HEADER_INFO_DATA_ROLE)
            | if self.cable_plug {
                MESSAGE_HEADER_INFO_CABLE_PLUG
            } else {
                0
            }
    }
}

/// Outcome of one transmission attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum TransmitResult {
    /// The controller received a GoodCRC for the message.
    Success,
    /// The controller discarded the message without transmitting it.
    Discarded,
    /// Transmission failed after the configured retries.
    Failed,
}

/// A bounded, allocation-free USB PD message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct PdPacket {
    frame: FrameType,
    header: u16,
    payload: [u8; MAX_PD_PAYLOAD_BYTES],
    payload_len: u8,
}

impl PdPacket {
    /// Construct a message after checking that the PD header object count matches `payload`.
    pub fn new(frame: FrameType, header: u16, payload: &[u8]) -> Result<Self, PacketError> {
        if payload.len() > MAX_PD_PAYLOAD_BYTES {
            return Err(PacketError::PayloadTooLong {
                actual: payload.len(),
            });
        }

        let expected = Self::payload_len_from_header(header);
        if payload.len() != expected {
            return Err(PacketError::PayloadLengthMismatch {
                expected,
                actual: payload.len(),
            });
        }

        let mut storage = [0; MAX_PD_PAYLOAD_BYTES];
        storage[..payload.len()].copy_from_slice(payload);
        Ok(Self {
            frame,
            header,
            payload: storage,
            payload_len: payload.len() as u8,
        })
    }

    pub(crate) const fn from_buffer(
        frame: FrameType,
        header: u16,
        payload: [u8; MAX_PD_PAYLOAD_BYTES],
    ) -> Self {
        Self {
            frame,
            header,
            payload,
            payload_len: Self::payload_len_from_header(header) as u8,
        }
    }

    /// Return the frame type.
    pub const fn frame(self) -> FrameType {
        self.frame
    }

    /// Return the raw USB PD header.
    pub const fn header(self) -> u16 {
        self.header
    }

    /// Return the payload bytes, without trailing padding.
    pub fn payload(&self) -> &[u8] {
        &self.payload[..usize::from(self.payload_len)]
    }

    /// Return the number of 32-bit data objects carried by the message.
    pub const fn data_object_count(self) -> usize {
        (self.payload_len as usize) / 4
    }

    /// Return the payload length implied by a USB PD header's data-object count.
    pub const fn payload_len_from_header(header: u16) -> usize {
        ((header >> 12) & 0b111) as usize * 4
    }
}

/// Every flag the controller can raise, which is also every maskable flag.
const ALL_ALERT_BITS: u16 = ALERT_CC_STATUS
    | ALERT_POWER_STATUS
    | ALERT_RX_SOP_MSG_STATUS
    | ALERT_RX_HARD_RESET
    | ALERT_TX_FAIL
    | ALERT_TX_DISCARD
    | ALERT_TX_SUCCESS
    | ALERT_FAULT
    | ALERT_RX_BUF_OVERFLOW;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_requires_the_complete_vendor_and_product_pair() {
        let matching = Identity {
            vendor_id: crate::VENDOR_ID,
            product_id: crate::PRODUCT_ID,
            device_id: 0,
        };
        assert!(matching.is_husb311());

        // The vendor low byte alone is 0x99, whose high nibble is not a unique identifier.
        assert!(
            !Identity {
                vendor_id: 0x2e99,
                product_id: 0x0312,
                ..matching
            }
            .is_husb311()
        );
        assert!(
            !Identity {
                vendor_id: 0x0099,
                product_id: crate::PRODUCT_ID,
                ..matching
            }
            .is_husb311()
        );
    }

    #[test]
    fn alert_flags_decode_and_stay_inside_the_documented_bits() {
        let alert = Alert::from_bits(0xffff);
        assert_eq!(alert.bits(), ALL_ALERT_BITS);
        assert!(alert.contains(Alert::TX_SUCCEEDED));
        assert!(alert.has_transmit_result());
        assert!(alert.has_received_message());
        assert!(!Alert::NONE.has_transmit_result());
        assert!(Alert::FAULT.contains(Alert::FAULT));
        assert!(!Alert::from_bits(ALERT_TX_SUCCESS).intersects(Alert::FAULT));
    }

    #[test]
    fn receive_masks_check_the_documented_bits() {
        assert_eq!(ReceiveSopMask::NONE.bits(), 0);
        assert_eq!(ReceiveSopMask::ALL.bits(), 0b0111_1111);
        assert_eq!(ReceiveSopMask::CABLE.bits(), 0b0001_1110);
    }

    #[test]
    fn role_control_encodes_pulls_in_the_documented_bits() {
        assert_eq!(RoleControl::OPEN.bits(), 0x0f);
        assert_eq!(RoleControl::SINK.bits(), 0b1010);
        assert_eq!(RoleControl::source(RpLevel::ThreeAmp).bits(), 0b0010_0101);
        assert_eq!(
            RoleControl::source(RpLevel::OnePointFiveAmp).bits(),
            0b0001_0101
        );
    }

    #[test]
    fn message_header_info_places_each_field_once() {
        let info = MessageHeaderInfo {
            power_role: PowerRole::Source,
            data_role: DataRole::Dfp,
            pd_revision: PdRevision::Rev30,
            cable_plug: false,
        };
        assert_eq!(info.bits(), 0b0000_1101);
    }

    #[test]
    fn status_decoders_report_each_documented_bit() {
        let power = PowerStatus::from_register(0b0000_1100);
        assert!(!power.tcpc_initial());
        assert!(power.vbus_present());
        assert!(power.vbus_present_detection_enabled());

        let fault = FaultStatus::from_register(0b0100_0001);
        assert!(fault.i2c_error());
        assert_eq!(fault.bits(), 0b0100_0001);
    }

    #[test]
    fn cc_status_decodes_per_role() {
        // Sink role: `10b` reports the current the source advertises, not a pull.
        let sink = CcStatus::from_register(0b0011_1011);
        assert_eq!(sink.cc1(CcPull::Rd), CcObservation::SinkThreeAmp);
        assert_eq!(sink.cc2(CcPull::Rd), CcObservation::SinkOnePointFiveAmp);
        assert_eq!(sink.connect_result(), ConnectResult::Rd);
        assert!(sink.look4connection_pending());

        // Source role: the same field reports the partner's termination.
        let source = CcStatus::from_register(0b0000_1001);
        assert_eq!(source.cc1(CcPull::Rp), CcObservation::Ra);
        assert_eq!(source.cc2(CcPull::Rp), CcObservation::Rd);
        assert_eq!(source.connect_result(), ConnectResult::Rp);

        // An open pin carries no meaning, and `11b` is reserved while presenting Rp.
        assert_eq!(source.cc1(CcPull::Open), CcObservation::Reserved);
        assert_eq!(
            CcStatus::from_register(0b0000_0011).cc1(CcPull::Rp),
            CcObservation::Reserved
        );
    }

    #[test]
    fn packet_rejects_a_payload_that_contradicts_the_header() {
        assert_eq!(
            PdPacket::new(FrameType::Sop, 1 << 12, &[]),
            Err(PacketError::PayloadLengthMismatch {
                expected: 4,
                actual: 0,
            })
        );
        assert_eq!(
            PdPacket::new(FrameType::Sop, 0, &[0; 29]),
            Err(PacketError::PayloadTooLong { actual: 29 })
        );
    }

    #[test]
    fn packet_exposes_only_the_declared_payload() {
        let packet = PdPacket::new(FrameType::Sop, 2 << 12, &[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        assert_eq!(packet.data_object_count(), 2);
        assert_eq!(packet.payload(), &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(packet.frame(), FrameType::Sop);
        assert_eq!(packet.header(), 2 << 12);
    }
}
