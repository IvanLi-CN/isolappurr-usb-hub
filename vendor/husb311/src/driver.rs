//! HUSB311 driver implementation.

#[cfg(not(feature = "async"))]
use embedded_hal::i2c::I2c;
#[cfg(feature = "async")]
use embedded_hal_async::i2c::I2c;

use crate::{
    DEFAULT_ADDRESS, MAX_PD_PAYLOAD_BYTES,
    error::{Error, PacketError, ReceiveError},
    registers::{
        ALERT_TRANSMIT_RESULT, Command, FrameType, Register, SOFT_RESET_ASSERT,
        TCPC_CONTROL_BIST_TEST_MODE, TCPC_CONTROL_PLUG_ORIENTATION, TX_FRAME_TYPE_FRAME_MASK,
        TX_FRAME_TYPE_RETRY_MASK, TX_FRAME_TYPE_RETRY_SHIFT,
    },
    types::{
        Alert, AlertMasks, CcStatus, FaultStatus, Identity, MessageHeaderInfo, PdPacket,
        PowerStatus, PowerStatusMask, ReceiveSopMask, RetryCount, RoleControl, TransmitResult,
    },
};

/// Bytes the receive buffer reports: one frame type, one header, seven data objects.
const RX_BUFFER_BYTES: usize = 1 + 2 + MAX_PD_PAYLOAD_BYTES;

/// Smallest byte count that still carries a message header.
const RX_MIN_HEADER_BYTES: usize = 3;

/// Largest byte count the transmit command accepts: one header and seven data objects.
const TX_MAX_BYTES: usize = 2 + MAX_PD_PAYLOAD_BYTES;

/// HUSB311 port controller that owns its I2C bus.
pub struct Husb311<I2C> {
    i2c: I2C,
    address: u8,
}

impl<I2C> Husb311<I2C> {
    /// Construct a driver at [`DEFAULT_ADDRESS`].
    pub fn new(i2c: I2C) -> Self {
        Self::with_address(i2c, DEFAULT_ADDRESS)
    }

    /// Construct a driver with an explicitly selected 7-bit I2C address.
    pub fn with_address(i2c: I2C, address: u8) -> Self {
        Self { i2c, address }
    }

    /// Return the configured 7-bit I2C address.
    pub const fn address(&self) -> u8 {
        self.address
    }

    /// Release ownership of the I2C bus.
    pub fn release(self) -> I2C {
        self.i2c
    }
}

#[maybe_async_cfg::maybe(
    sync(cfg(not(feature = "async")), self = "Husb311",),
    async(feature = "async", keep_self)
)]
impl<I2C> Husb311<I2C>
where
    I2C: I2c,
{
    /// Read the three 16-bit identity registers as one observation.
    ///
    /// Compare the result with [`Identity::is_husb311`]; a single byte or nibble is not an
    /// identity.
    pub async fn identity(&mut self) -> Result<Identity, Error<I2C::Error>> {
        Ok(Identity {
            vendor_id: self.read16(Register::VendorId).await?,
            product_id: self.read16(Register::ProductId).await?,
            device_id: self.read16(Register::DeviceId).await?,
        })
    }

    /// Read the USB Type-C specification revision register.
    pub async fn usb_type_c_revision(&mut self) -> Result<u8, Error<I2C::Error>> {
        self.read8(Register::UsbTypeCRev).await
    }

    /// Read the USB PD revision register.
    pub async fn usb_pd_revision(&mut self) -> Result<u8, Error<I2C::Error>> {
        self.read8(Register::UsbPdRev).await
    }

    /// Write the vendor-area soft reset.
    ///
    /// The controller restarts afterwards and raises every alert. Only the registers below `0x10`
    /// are guaranteed to read correctly until initialization finishes: poll
    /// [`Self::power_status`] until [`crate::PowerStatus::tcpc_initial`] is false, or wait the
    /// documented initialization delay, before trusting the status registers.
    pub async fn soft_reset(&mut self) -> Result<(), Error<I2C::Error>> {
        self.write8(Register::SoftReset, SOFT_RESET_ASSERT).await
    }

    /// Apply the documented reset state without touching an undocumented register.
    ///
    /// The port is left presenting open CC with every alert enabled and nothing received.
    /// Power-on reset is the only reset this part documents; see [`Self::soft_reset`] for the
    /// vendor-area write that not every revision answers.
    pub async fn init(&mut self) -> Result<(), Error<I2C::Error>> {
        // The published register table ends at 0x6F and documents no reset
        // register, so `init` must not depend on the vendor-area 0xA0 write.
        // Recovering a wedged part needs a power cycle on this chip.
        self.set_role_control(RoleControl::OPEN).await?;
        self.set_receive_detect(ReceiveSopMask::NONE).await?;
        self.clear_alert(Alert::ALL).await?;
        self.clear_fault_status().await?;
        self.set_alert_masks(AlertMasks::ALL).await
    }

    /// Set the termination presented on both CC pins.
    pub async fn set_role_control(
        &mut self,
        control: RoleControl,
    ) -> Result<(), Error<I2C::Error>> {
        self.write8(Register::RoleControl, control.bits()).await
    }

    /// Set the power role, data role, and specification revision of transmitted messages.
    pub async fn set_message_header_info(
        &mut self,
        info: MessageHeaderInfo,
    ) -> Result<(), Error<I2C::Error>> {
        self.write8(Register::MessageHeaderInfo, info.bits()).await
    }

    /// Select which frame types the receiver accepts.
    pub async fn set_receive_detect(
        &mut self,
        mask: ReceiveSopMask,
    ) -> Result<(), Error<I2C::Error>> {
        self.write8(Register::ReceiveDetect, mask.bits()).await
    }

    /// Set which alert flags may raise an interrupt on `INT_N`.
    pub async fn set_alert_masks(&mut self, masks: AlertMasks) -> Result<(), Error<I2C::Error>> {
        self.write16(Register::AlertMaskL, masks.bits()).await
    }

    /// Set which power-status changes may raise an interrupt on `INT_N`.
    pub async fn set_power_status_mask(
        &mut self,
        mask: PowerStatusMask,
    ) -> Result<(), Error<I2C::Error>> {
        self.write8(Register::PowerStatusMask, mask.bits()).await
    }

    /// Select the CC pin the controller uses for transmission.
    ///
    /// `flipped` is the orientation the controller reports once a partner is attached.
    pub async fn set_plug_orientation(&mut self, flipped: bool) -> Result<(), Error<I2C::Error>> {
        self.update8(Register::TcpcControl, |value| {
            let cleared = value & !TCPC_CONTROL_PLUG_ORIENTATION;
            if flipped {
                cleared | TCPC_CONTROL_PLUG_ORIENTATION
            } else {
                cleared
            }
        })
        .await
    }

    /// Enable or disable the built-in self test mode.
    pub async fn set_bist_mode(&mut self, enabled: bool) -> Result<(), Error<I2C::Error>> {
        self.update8(Register::TcpcControl, |value| {
            let cleared = value & !TCPC_CONTROL_BIST_TEST_MODE;
            if enabled {
                cleared | TCPC_CONTROL_BIST_TEST_MODE
            } else {
                cleared
            }
        })
        .await
    }

    /// Read the CC status register.
    pub async fn cc_status(&mut self) -> Result<CcStatus, Error<I2C::Error>> {
        Ok(CcStatus::from_register(
            self.read8(Register::CcStatus).await?,
        ))
    }

    /// Read the power status register.
    pub async fn power_status(&mut self) -> Result<PowerStatus, Error<I2C::Error>> {
        Ok(PowerStatus::from_register(
            self.read8(Register::PowerStatus).await?,
        ))
    }

    /// Read the fault status register.
    pub async fn fault_status(&mut self) -> Result<FaultStatus, Error<I2C::Error>> {
        Ok(FaultStatus::from_register(
            self.read8(Register::FaultStatus).await?,
        ))
    }

    /// Read the alert flags without clearing them.
    pub async fn alert(&mut self) -> Result<Alert, Error<I2C::Error>> {
        Ok(Alert::from_bits(self.read16(Register::AlertL).await?))
    }

    /// Clear the given alert flags.
    ///
    /// Alert bits are write-one-to-clear, so only the flags named in `alert` are cleared.
    pub async fn clear_alert(&mut self, alert: Alert) -> Result<(), Error<I2C::Error>> {
        self.write16(Register::AlertL, alert.bits()).await
    }

    /// Clear every latched fault.
    pub async fn clear_fault_status(&mut self) -> Result<(), Error<I2C::Error>> {
        self.write8(Register::FaultStatus, 0xff).await
    }

    /// Issue one of the four accepted controller commands.
    pub async fn command(&mut self, command: Command) -> Result<(), Error<I2C::Error>> {
        self.write8(Register::Command, command.bits()).await
    }

    /// Queue one message for transmission with the maximum retry count.
    ///
    /// The controller needs the byte count, the message header, and the payload in a single I2C
    /// transaction, and starts transmitting when the frame type is written. This call does not
    /// wait for the outcome: read it with [`Self::take_transmit_result`] after the transmit alert
    /// fires.
    pub async fn transmit(&mut self, packet: &PdPacket) -> Result<(), Error<I2C::Error>> {
        self.transmit_with_retries(packet, RetryCount::MAX).await
    }

    /// Queue one message for transmission with an explicit retry count.
    pub async fn transmit_with_retries(
        &mut self,
        packet: &PdPacket,
        retries: RetryCount,
    ) -> Result<(), Error<I2C::Error>> {
        let payload = packet.payload();
        let byte_count = 2 + payload.len();
        if byte_count > TX_MAX_BYTES {
            return Err(PacketError::PayloadTooLong {
                actual: payload.len(),
            }
            .into());
        }

        let mut frame = [0u8; 4 + MAX_PD_PAYLOAD_BYTES];
        frame[0] = Register::TxByteCount.address();
        frame[1] = byte_count as u8;
        frame[2..4].copy_from_slice(&packet.header().to_le_bytes());
        frame[4..4 + payload.len()].copy_from_slice(payload);
        self.i2c
            .write(self.address, &frame[..4 + payload.len()])
            .await
            .map_err(Error::I2c)?;

        let retry_bits = (retries.bits() << TX_FRAME_TYPE_RETRY_SHIFT) & TX_FRAME_TYPE_RETRY_MASK;
        self.write8(
            Register::TxBufFrameType,
            retry_bits | (packet.frame().bits() & TX_FRAME_TYPE_FRAME_MASK),
        )
        .await
    }

    /// Consume a finished transmission result, if one is pending.
    ///
    /// The transmit flags are cleared, so each attempt is reported once.
    /// Discard any latched transmit outcome before starting a new frame.
    pub async fn clear_transmit_result(&mut self) -> Result<(), Error<I2C::Error>> {
        self.clear_alert(Alert::from_bits(ALERT_TRANSMIT_RESULT))
            .await
    }

    /// Consume a latched transmit outcome, if the controller reported one.
    ///
    /// Success wins over the failure bits: they latch independently, so a
    /// stale failure from an earlier attempt can sit beside this frame's
    /// success.
    pub async fn take_transmit_result(
        &mut self,
    ) -> Result<Option<TransmitResult>, Error<I2C::Error>> {
        let alert = self.alert().await?;
        if !alert.has_transmit_result() {
            return Ok(None);
        }
        self.clear_alert(Alert::from_bits(ALERT_TRANSMIT_RESULT))
            .await?;
        // The three bits are latched independently. A stale failure bit from an
        // earlier attempt can therefore sit beside the success of the current
        // one, so success has to win: treating that pair as a failure makes a
        // delivered message look lost and drives the sink into a needless Hard
        // Reset loop.
        Ok(Some(if alert.contains(Alert::TX_SUCCEEDED) {
            TransmitResult::Success
        } else if alert.contains(Alert::TX_DISCARDED) {
            TransmitResult::Discarded
        } else {
            TransmitResult::Failed
        }))
    }

    /// Read the receive-buffer byte count without consuming a message.
    pub async fn rx_byte_count(&mut self) -> Result<u8, Error<I2C::Error>> {
        self.read8(Register::RxByteCount).await
    }

    /// Discard a message left in the receive buffer by a previous session.
    ///
    /// The part will not answer PD traffic until the buffer is consumed and
    /// `Alert[2]` is cleared, so start-up must drain whatever is already there.
    pub async fn drain_rx(&mut self) -> Result<usize, Error<I2C::Error>> {
        let mut drained = 0usize;
        while drained < 8 {
            let count = usize::from(self.read8(Register::RxByteCount).await?);
            if count == 0 {
                break;
            }
            if count > RX_BUFFER_BYTES {
                break;
            }
            let mut buffer = [0u8; RX_BUFFER_BYTES];
            self.i2c
                .write_read(
                    self.address,
                    &[Register::RxBufFrameType.address()],
                    &mut buffer[..count],
                )
                .await
                .map_err(Error::I2c)?;
            self.clear_alert(Alert::RX_SOP_MESSAGE.union(Alert::RX_BUFFER_OVERFLOW))
                .await?;
            drained += 1;
        }
        Ok(drained)
    }

    /// Read back the CC termination configuration.
    pub async fn role_control(&mut self) -> Result<u8, Error<I2C::Error>> {
        self.read8(Register::RoleControl).await
    }

    /// Read back which frame types the receiver accepts.
    pub async fn receive_detect(&mut self) -> Result<u8, Error<I2C::Error>> {
        self.read8(Register::ReceiveDetect).await
    }

    /// Take the buffered received message, if the receive buffer holds one.
    ///
    /// The receive alert is not cleared here: clear [`Alert::RX_SOP_MESSAGE`] once the message has
    /// been handled, so a failed read stays visible.
    pub async fn receive(&mut self) -> Result<Option<PdPacket>, Error<I2C::Error>> {
        let count = usize::from(self.read8(Register::RxByteCount).await?);
        if count == 0 {
            return Ok(None);
        }
        if count > RX_BUFFER_BYTES {
            return Err(ReceiveError::ByteCountTooLong(count as u8).into());
        }
        if count == 2 {
            return Err(ReceiveError::ByteCountTooShort(count as u8).into());
        }

        let mut buffer = [0u8; RX_BUFFER_BYTES];
        self.i2c
            .write_read(
                self.address,
                &[Register::RxBufFrameType.address()],
                &mut buffer[..count],
            )
            .await
            .map_err(Error::I2c)?;

        let frame =
            FrameType::from_bits(buffer[0]).ok_or(ReceiveError::InvalidFrameType(buffer[0]))?;
        // The datasheet requires the TCPM to release the receive buffer by
        // writing Alert[2] (RX_SOP_MSG_STATUS). Until that write lands the part
        // refuses to respond to any further PD message, so a missed release
        // stalls the whole port.
        self.clear_alert(Alert::RX_SOP_MESSAGE.union(Alert::RX_BUFFER_OVERFLOW))
            .await?;
        if count < RX_MIN_HEADER_BYTES {
            // A reset frame carries no message header and no payload.
            return Ok(Some(PdPacket::from_buffer(
                frame,
                0,
                [0; MAX_PD_PAYLOAD_BYTES],
            )));
        }

        let payload_len = count - RX_MIN_HEADER_BYTES;
        if payload_len % 4 != 0 {
            return Err(ReceiveError::PayloadNotAligned {
                payload: payload_len,
            }
            .into());
        }
        let header = u16::from_le_bytes([buffer[1], buffer[2]]);
        let mut payload = [0u8; MAX_PD_PAYLOAD_BYTES];
        payload[..payload_len].copy_from_slice(&buffer[RX_MIN_HEADER_BYTES..count]);
        Ok(Some(PdPacket::from_buffer(frame, header, payload)))
    }

    /// Send Hard Reset signalling without a message header.
    pub async fn hard_reset(&mut self) -> Result<(), Error<I2C::Error>> {
        self.write8(Register::TxBufFrameType, FrameType::HardReset.bits())
            .await
    }

    /// Send Cable Reset signalling without a message header.
    pub async fn cable_reset(&mut self) -> Result<(), Error<I2C::Error>> {
        self.write8(Register::TxBufFrameType, FrameType::CableReset.bits())
            .await
    }

    /// Read one 8-bit register.
    async fn read8(&mut self, register: Register) -> Result<u8, Error<I2C::Error>> {
        let mut value = [0u8; 1];
        self.i2c
            .write_read(self.address, &[register.address()], &mut value)
            .await
            .map_err(Error::I2c)?;
        Ok(value[0])
    }

    /// Write one 8-bit register.
    async fn write8(&mut self, register: Register, value: u8) -> Result<(), Error<I2C::Error>> {
        self.i2c
            .write(self.address, &[register.address(), value])
            .await
            .map_err(Error::I2c)
    }

    /// Read one 16-bit register pair, low byte first.
    async fn read16(&mut self, register: Register) -> Result<u16, Error<I2C::Error>> {
        let mut value = [0u8; 2];
        self.i2c
            .write_read(self.address, &[register.address()], &mut value)
            .await
            .map_err(Error::I2c)?;
        Ok(u16::from_le_bytes(value))
    }

    /// Write one 16-bit register pair, low byte first.
    async fn write16(&mut self, register: Register, value: u16) -> Result<(), Error<I2C::Error>> {
        let bytes = value.to_le_bytes();
        self.i2c
            .write(self.address, &[register.address(), bytes[0], bytes[1]])
            .await
            .map_err(Error::I2c)
    }

    /// Read, modify, and write one 8-bit register.
    async fn update8<F>(&mut self, register: Register, update: F) -> Result<(), Error<I2C::Error>>
    where
        F: FnOnce(u8) -> u8,
    {
        let value = self.read8(register).await?;
        self.write8(register, update(value)).await
    }
}
