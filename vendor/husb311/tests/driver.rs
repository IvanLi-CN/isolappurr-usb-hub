use embedded_hal_mock::eh1::i2c::{Mock as I2cMock, Transaction as I2cTransaction};
use husb311::{
    DEFAULT_ADDRESS, DataRole, FrameType, Husb311, MessageHeaderInfo, PacketError, PdPacket,
    PdRevision, PowerRole, PowerStatusMask, RoleControl,
};

#[cfg(not(feature = "async"))]
use embedded_hal::i2c::ErrorKind;
#[cfg(not(feature = "async"))]
use husb311::{
    Alert, AlertMasks, CcObservation, CcPull, CcStatus, Command, ConnectResult, Error, FaultStatus,
    PRODUCT_ID, PowerStatus, ReceiveError, ReceiveSopMask, RetryCount, RpLevel, TransmitResult,
    VENDOR_ID,
};

/// Soft reset lives in the vendor block; only the async smoke test writes it.
#[cfg(feature = "async")]
const SOFT_RESET: u8 = 0xa0;
/// The receive byte count is read by both the sync and async receive paths.
const RX_BYTE_COUNT: u8 = 0x30;

fn read8(register: u8, value: u8) -> I2cTransaction {
    I2cTransaction::write_read(DEFAULT_ADDRESS, vec![register], vec![value])
}

fn write8(register: u8, value: u8) -> I2cTransaction {
    I2cTransaction::write(DEFAULT_ADDRESS, vec![register, value])
}

/// Register addresses, helpers, and expectations used only by the synchronous API.
#[cfg(not(feature = "async"))]
mod sync_only {
    use super::{DEFAULT_ADDRESS, I2cTransaction};

    pub const VENDOR_ID_REGISTER: u8 = 0x00;
    pub const PRODUCT_ID_REGISTER: u8 = 0x02;
    pub const DEVICE_ID_REGISTER: u8 = 0x04;
    pub const ALERT: u8 = 0x10;
    pub const ALERT_MASK: u8 = 0x12;
    pub const POWER_STATUS_MASK: u8 = 0x14;
    pub const ROLE_CONTROL: u8 = 0x1a;
    pub const CC_STATUS: u8 = 0x1d;
    pub const POWER_STATUS: u8 = 0x1e;
    pub const FAULT_STATUS: u8 = 0x1f;
    pub const COMMAND: u8 = 0x23;
    pub const MESSAGE_HEADER_INFO: u8 = 0x2e;
    pub const RECEIVE_DETECT: u8 = 0x2f;
    pub const RX_BUF_FRAME_TYPE: u8 = 0x31;
    pub const TRANSMIT: u8 = 0x50;
    pub const TX_BYTE_COUNT: u8 = 0x51;

    pub fn read16(register: u8, value: u16) -> I2cTransaction {
        I2cTransaction::write_read(
            DEFAULT_ADDRESS,
            vec![register],
            value.to_le_bytes().to_vec(),
        )
    }

    pub fn write16(register: u8, value: u16) -> I2cTransaction {
        let bytes = value.to_le_bytes();
        I2cTransaction::write(DEFAULT_ADDRESS, vec![register, bytes[0], bytes[1]])
    }
}

#[cfg(not(feature = "async"))]
use sync_only::*;

/// Every transmit-result flag, which is what a result read clears.
#[cfg(not(feature = "async"))]
const TRANSMIT_RESULT_FLAGS: u16 = husb311::Alert::TX_SUCCEEDED.bits()
    | husb311::Alert::TX_FAILED.bits()
    | husb311::Alert::TX_DISCARDED.bits();
#[test]
fn construction_uses_the_documented_address_and_releases_the_bus() {
    let bus = I2cMock::new(&[]);
    let driver = Husb311::new(bus);
    assert_eq!(driver.address(), DEFAULT_ADDRESS);
    driver.release().done();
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
}

#[test]
fn packet_rejects_a_payload_larger_than_the_buffer() {
    assert_eq!(
        PdPacket::new(FrameType::Sop, 0, &[0; 29]),
        Err(PacketError::PayloadTooLong { actual: 29 })
    );
}

#[test]
fn role_control_and_header_info_expose_typed_encodings() {
    assert_eq!(RoleControl::SINK.bits(), 0b1010);
    assert_eq!(
        MessageHeaderInfo {
            power_role: PowerRole::Source,
            data_role: DataRole::Dfp,
            pd_revision: PdRevision::Rev30,
            cable_plug: false,
        }
        .bits(),
        0b0000_1101
    );
    assert_eq!(PowerStatusMask::VBUS_PRESENT.bits(), 1 << 2);
}

#[cfg(not(feature = "async"))]
#[test]
fn identity_reads_three_pairs_and_names_the_part() {
    let expectations = [
        read16(VENDOR_ID_REGISTER, VENDOR_ID),
        read16(PRODUCT_ID_REGISTER, PRODUCT_ID),
        read16(DEVICE_ID_REGISTER, 0x0000),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    let identity = driver.identity().unwrap();
    assert!(identity.is_husb311());
    assert_eq!(identity.device_id, 0x0000);
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn identity_does_not_accept_the_vendor_low_byte_alone() {
    let expectations = [
        read16(VENDOR_ID_REGISTER, VENDOR_ID),
        read16(PRODUCT_ID_REGISTER, 0x0312),
        read16(DEVICE_ID_REGISTER, 0x0000),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    assert!(!driver.identity().unwrap().is_husb311());
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn init_leaves_open_cc_with_every_alert_enabled_without_a_reset_write() {
    // The published register table documents no reset register, so init must
    // not depend on the vendor-area 0xA0 write.
    let expectations = [
        write8(ROLE_CONTROL, RoleControl::OPEN.bits()),
        write8(RECEIVE_DETECT, ReceiveSopMask::NONE.bits()),
        write16(ALERT, Alert::ALL.bits()),
        write8(FAULT_STATUS, 0xff),
        write16(ALERT_MASK, AlertMasks::ALL.bits()),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    driver.init().unwrap();
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn role_control_signs_the_sink_and_the_source_pulls() {
    let expectations = [
        write8(ROLE_CONTROL, RoleControl::SINK.bits()),
        write8(ROLE_CONTROL, RoleControl::source(RpLevel::ThreeAmp).bits()),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    driver.set_role_control(RoleControl::SINK).unwrap();
    driver
        .set_role_control(RoleControl::source(RpLevel::ThreeAmp))
        .unwrap();
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn message_header_info_writes_the_role_revision_and_cable_bits() {
    let info = MessageHeaderInfo {
        power_role: PowerRole::Sink,
        data_role: DataRole::Ufp,
        pd_revision: PdRevision::Rev30,
        cable_plug: true,
    };
    let bus = I2cMock::new(&[write8(MESSAGE_HEADER_INFO, info.bits())]);
    let mut driver = Husb311::new(bus);

    driver.set_message_header_info(info).unwrap();
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn alert_reads_both_bytes_and_clears_only_the_named_flags() {
    let expectations = [
        read16(ALERT, 0x0044),
        write16(
            ALERT,
            Alert::RX_SOP_MESSAGE.union(Alert::TX_SUCCEEDED).bits(),
        ),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    let alert = driver.alert().unwrap();
    assert!(alert.contains(Alert::RX_SOP_MESSAGE));
    assert!(alert.contains(Alert::TX_SUCCEEDED));
    assert!(!alert.contains(Alert::FAULT));
    driver
        .clear_alert(Alert::RX_SOP_MESSAGE.union(Alert::TX_SUCCEEDED))
        .unwrap();
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn transmit_writes_the_buffer_in_one_transaction_then_the_frame_type() {
    let packet = PdPacket::new(FrameType::Sop, 1 << 12, &[0xaa, 0xbb, 0xcc, 0xdd]).unwrap();
    let expectations = [
        I2cTransaction::write(
            DEFAULT_ADDRESS,
            vec![TX_BYTE_COUNT, 6, 0x00, 0x10, 0xaa, 0xbb, 0xcc, 0xdd],
        ),
        write8(
            TRANSMIT,
            RetryCount::MAX.bits() << 4 | FrameType::Sop.bits(),
        ),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    driver.transmit(&packet).unwrap();
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn transmit_honours_an_explicit_retry_count() {
    let packet = PdPacket::new(FrameType::SopPrime, 0, &[]).unwrap();
    let expectations = [
        I2cTransaction::write(DEFAULT_ADDRESS, vec![TX_BYTE_COUNT, 2, 0x00, 0x00]),
        write8(TRANSMIT, FrameType::SopPrime.bits()),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    driver
        .transmit_with_retries(&packet, RetryCount::NONE)
        .unwrap();
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn take_transmit_result_classifies_each_outcome_and_clears_the_flags() {
    let cases = [
        (Alert::TX_SUCCEEDED, TransmitResult::Success),
        (Alert::TX_DISCARDED, TransmitResult::Discarded),
        (Alert::TX_FAILED, TransmitResult::Failed),
        (
            Alert::TX_SUCCEEDED.union(Alert::TX_FAILED),
            // The bits latch independently, so a stale failure sits beside
            // this frame's success. Success has to win; reading the pair as a
            // failure drives the sink into a needless Hard Reset loop.
            TransmitResult::Success,
        ),
        (
            Alert::TX_SUCCEEDED.union(Alert::TX_DISCARDED),
            TransmitResult::Success,
        ),
    ];

    for (alert, expected) in cases {
        let expectations = [
            read16(ALERT, alert.bits()),
            write16(ALERT, TRANSMIT_RESULT_FLAGS),
        ];
        let bus = I2cMock::new(&expectations);
        let mut driver = Husb311::new(bus);

        assert_eq!(driver.take_transmit_result().unwrap(), Some(expected));
        driver.release().done();
    }
}

#[cfg(not(feature = "async"))]
#[test]
fn take_transmit_result_reports_nothing_without_a_finished_attempt() {
    let bus = I2cMock::new(&[read16(ALERT, Alert::RX_SOP_MESSAGE.bits())]);
    let mut driver = Husb311::new(bus);

    assert_eq!(driver.take_transmit_result().unwrap(), None);
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn receive_reports_no_message_for_an_empty_buffer() {
    let bus = I2cMock::new(&[read8(RX_BYTE_COUNT, 0)]);
    let mut driver = Husb311::new(bus);

    assert_eq!(driver.receive().unwrap(), None);
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn receive_reads_only_the_reported_byte_count() {
    let expectations = [
        read8(RX_BYTE_COUNT, 7),
        I2cTransaction::write_read(
            DEFAULT_ADDRESS,
            vec![RX_BUF_FRAME_TYPE],
            vec![0, 0x00, 0x10, 1, 2, 3, 4],
        ),
        write16(
            ALERT,
            Alert::RX_SOP_MESSAGE
                .union(Alert::RX_BUFFER_OVERFLOW)
                .bits(),
        ),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    let packet = driver.receive().unwrap().unwrap();
    assert_eq!(packet.frame(), FrameType::Sop);
    assert_eq!(packet.header(), 1 << 12);
    assert_eq!(packet.payload(), &[1, 2, 3, 4]);
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn receive_accepts_a_headerless_reset_frame() {
    let expectations = [
        read8(RX_BYTE_COUNT, 1),
        I2cTransaction::write_read(DEFAULT_ADDRESS, vec![RX_BUF_FRAME_TYPE], vec![5]),
        write16(
            ALERT,
            Alert::RX_SOP_MESSAGE
                .union(Alert::RX_BUFFER_OVERFLOW)
                .bits(),
        ),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    let packet = driver.receive().unwrap().unwrap();
    assert_eq!(packet.frame(), FrameType::HardReset);
    assert_eq!(packet.data_object_count(), 0);
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn receive_rejects_a_count_that_cannot_hold_a_header() {
    let bus = I2cMock::new(&[read8(RX_BYTE_COUNT, 2)]);
    let mut driver = Husb311::new(bus);

    assert_eq!(
        driver.receive(),
        Err(Error::Receive(ReceiveError::ByteCountTooShort(2)))
    );
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn receive_rejects_a_count_beyond_the_buffer() {
    let bus = I2cMock::new(&[read8(RX_BYTE_COUNT, 32)]);
    let mut driver = Husb311::new(bus);

    assert_eq!(
        driver.receive(),
        Err(Error::Receive(ReceiveError::ByteCountTooLong(32)))
    );
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn receive_rejects_an_unaligned_payload() {
    let expectations = [
        read8(RX_BYTE_COUNT, 4),
        I2cTransaction::write_read(
            DEFAULT_ADDRESS,
            vec![RX_BUF_FRAME_TYPE],
            vec![0, 0x00, 0x10, 0x00],
        ),
        write16(
            ALERT,
            Alert::RX_SOP_MESSAGE
                .union(Alert::RX_BUFFER_OVERFLOW)
                .bits(),
        ),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    assert_eq!(
        driver.receive(),
        Err(Error::Receive(ReceiveError::PayloadNotAligned {
            payload: 1
        }))
    );
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn receive_rejects_a_frame_type_the_controller_never_sends() {
    let expectations = [
        read8(RX_BYTE_COUNT, 3),
        I2cTransaction::write_read(
            DEFAULT_ADDRESS,
            vec![RX_BUF_FRAME_TYPE],
            vec![7, 0x00, 0x00],
        ),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    assert_eq!(
        driver.receive(),
        Err(Error::Receive(ReceiveError::InvalidFrameType(7)))
    );
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn reset_signalling_writes_the_frame_type_alone() {
    let expectations = [
        write8(TRANSMIT, FrameType::HardReset.bits()),
        write8(TRANSMIT, FrameType::CableReset.bits()),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    driver.hard_reset().unwrap();
    driver.cable_reset().unwrap();
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn status_registers_decode_the_documented_bits() {
    let expectations = [
        read8(CC_STATUS, 0b0000_0110),
        read8(POWER_STATUS, 0b0000_1100),
        read8(FAULT_STATUS, 0b0100_0001),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    let cc: CcStatus = driver.cc_status().unwrap();
    assert_eq!(cc.cc1_bits(), 0b10);
    assert_eq!(cc.cc2_bits(), 0b01);
    assert_eq!(cc.cc1(CcPull::Rd), CcObservation::SinkOnePointFiveAmp);
    assert_eq!(cc.connect_result(), ConnectResult::Rp);
    assert!(!cc.look4connection_pending());

    let power: PowerStatus = driver.power_status().unwrap();
    assert!(power.vbus_present());
    assert!(!power.tcpc_initial());

    let fault: FaultStatus = driver.fault_status().unwrap();
    assert!(fault.i2c_error());
    assert_eq!(fault.bits(), 0b0100_0001);
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn power_status_mask_enables_only_the_named_change() {
    let mask = PowerStatusMask::NONE.with(PowerStatusMask::VBUS_PRESENT);
    let bus = I2cMock::new(&[write8(POWER_STATUS_MASK, 1 << 2)]);
    let mut driver = Husb311::new(bus);

    driver.set_power_status_mask(mask).unwrap();
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn commands_and_receive_detection_write_their_documented_values() {
    let expectations = [
        write8(COMMAND, Command::Look4Connection.bits()),
        write8(COMMAND, Command::ResetReceiverBuffer.bits()),
        write8(RECEIVE_DETECT, ReceiveSopMask::ALL.bits()),
    ];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    driver.command(Command::Look4Connection).unwrap();
    driver.command(Command::ResetReceiverBuffer).unwrap();
    driver.set_receive_detect(ReceiveSopMask::ALL).unwrap();
    driver.release().done();
}

#[cfg(not(feature = "async"))]
#[test]
fn bus_errors_surface_as_i2c_errors() {
    let expectations = [read16(VENDOR_ID_REGISTER, 0).with_error(ErrorKind::Other)];
    let bus = I2cMock::new(&expectations);
    let mut driver = Husb311::new(bus);

    assert_eq!(driver.identity(), Err(Error::I2c(ErrorKind::Other)));
    driver.release().done();
}

#[cfg(feature = "async")]
#[test]
fn async_driver_keeps_the_same_transaction_semantics() {
    futures_executor::block_on(async {
        let expectations = [write8(SOFT_RESET, 1), read8(RX_BYTE_COUNT, 0)];
        let bus = I2cMock::new(&expectations);
        let mut driver = Husb311::new(bus);

        driver.soft_reset().await.unwrap();
        assert_eq!(driver.receive().await.unwrap(), None);
        driver.release().done();
    });
}
