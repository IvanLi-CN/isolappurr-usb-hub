//! Driver errors.

/// A malformed or unsupported packet construction error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum PacketError {
    /// The USB PD header data-object count does not match the supplied payload length.
    PayloadLengthMismatch {
        /// Payload length implied by the header.
        expected: usize,
        /// Payload length supplied by the caller.
        actual: usize,
    },
    /// The supplied payload exceeds the HUSB311 buffer limit.
    PayloadTooLong {
        /// Payload length supplied by the caller.
        actual: usize,
    },
}

/// A malformed frame read from the receive buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ReceiveError {
    /// The reported byte count cannot hold one frame type and one message header.
    ByteCountTooShort(u8),
    /// The reported byte count exceeds the HUSB311 receive buffer.
    ByteCountTooLong(u8),
    /// The frame type is not a value the HUSB311 documents.
    InvalidFrameType(u8),
    /// The payload length is not a whole number of 32-bit data objects.
    PayloadNotAligned {
        /// Payload length reported by the receive buffer.
        payload: usize,
    },
}

/// Error returned by a [`crate::Husb311`] operation.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Error<E> {
    /// The underlying I2C bus failed.
    I2c(E),
    /// A packet supplied for transmission was invalid.
    Packet(PacketError),
    /// A received frame was malformed.
    Receive(ReceiveError),
}

impl<E> From<PacketError> for Error<E> {
    fn from(value: PacketError) -> Self {
        Self::Packet(value)
    }
}

impl<E> From<ReceiveError> for Error<E> {
    fn from(value: ReceiveError) -> Self {
        Self::Receive(value)
    }
}
