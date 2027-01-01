fn classify_tps_error<E>(error: &tps55288::Error<E>) -> u8
where
    E: embedded_hal::i2c::Error,
{
    match error {
        tps55288::Error::I2c(bus) => match bus.kind() {
            embedded_hal::i2c::ErrorKind::NoAcknowledge(_) => 2,
            _ => 3,
        },
        _ => 4,
    }
}

fn classify_i2c_error<E>(error: &E) -> u8
where
    E: embedded_hal::i2c::Error,
{
    match error.kind() {
        embedded_hal::i2c::ErrorKind::NoAcknowledge(_) => 1,
        embedded_hal::i2c::ErrorKind::Bus => 2,
        embedded_hal::i2c::ErrorKind::ArbitrationLoss => 3,
        embedded_hal::i2c::ErrorKind::Overrun => 4,
        _ => 5,
    }
}

async fn probe_tps(i2c: &mut HusbI2cDevice) -> u8 {
    let mut dev = tps55288::Tps55288::with_address(
        &mut *i2c,
        isolapurr_usb_hub::pd_i2c::TPS55288_ADDR_7BIT,
    );
    match dev.read_reg(tps55288::registers::addr::MODE).await {
        Ok(_) => 1,
        Err(error) => classify_tps_error(&error),
    }
}

/// Program the TPS55288 output slew rate to 2.5 mV/us, safely below the
/// USB PD vSrcSlewPos limit of 30 mV/us. This is the device reset value,
/// written explicitly so the contract transition does not depend on POR
/// state after an abnormal shutdown.
async fn configure_tps_slew(i2c: &mut HusbI2cDevice) -> bool {
    use tps55288::data_types::{OcpDelay, VoutSlewRate};
    let mut dev = tps55288::Tps55288::with_address(
        &mut *i2c,
        isolapurr_usb_hub::pd_i2c::TPS55288_ADDR_7BIT,
    );
    dev.set_vout_sr(VoutSlewRate::Sr2p5MvPerUs, OcpDelay::Us128)
        .await
        .is_ok()
}

/// Verify the TPS55288 is enabled and has no latched fault. Output voltage
/// confirmation is U17 INA226; this only guards the converter state.
async fn tps_protection_ready(i2c: &mut HusbI2cDevice) -> bool {
    use tps55288::registers::{addr, ModeBits};
    let mut dev = tps55288::Tps55288::with_address(
        &mut *i2c,
        isolapurr_usb_hub::pd_i2c::TPS55288_ADDR_7BIT,
    );
    let Ok((_, faults)) = dev.read_status().await else {
        return false;
    };
    if faults.short_circuit || faults.over_current || faults.over_voltage {
        return false;
    }
    let Ok(mode_raw) = dev.read_reg(addr::MODE).await else {
        return false;
    };
    if !ModeBits::from_bits_truncate(mode_raw).contains(ModeBits::OE) {
        return false;
    }
    true
}

/// U17 INA226 bus-voltage register (0x02), 1.25 mV/LSB, big endian.
/// Initialize U17 before using its bus-voltage register. The tps-husb runtime
/// does not include the normal UI sampler, so discovery alone leaves INA226
/// in its reset/power-down configuration.
async fn init_rail_monitor(i2c: &mut HusbI2cDevice) -> bool {
    let config = ina226::Config {
        avg: ina226::AVG::_16,
        vbusct: ina226::VBUSCT::_1100us,
        vshct: ina226::VSHCT::_1100us,
        mode: ina226::MODE::ShuntBusVoltageContinuous,
    };
    let mut monitor = ina226::INA226::new(
        &mut *i2c,
        isolapurr_usb_hub::telemetry::hardware::INA226_U17_ADDR_7BIT,
    );
    monitor.set_configuration(&config).await.is_ok()
        && monitor
            .set_callibration_raw(isolapurr_usb_hub::telemetry::hardware::U17_CALIBRATION)
            .await
            .is_ok()
}

async fn read_rail_mv(i2c: &mut HusbI2cDevice) -> Result<u16, ()> {
    let mut monitor = ina226::INA226::new(
        &mut *i2c,
        isolapurr_usb_hub::telemetry::hardware::INA226_U17_ADDR_7BIT,
    );
    // INA226 bus voltage LSB is 1.25 mV. Use u32 arithmetic: 20 V is
    // 16000 LSB and raw * 125 overflows u16 above ~5.2 V.
    monitor
        .bus_voltage_raw()
        .await
        .map(isolapurr_firmware_core::telemetry::ina226_bus_voltage_mv)
        .map_err(|_| ())
}
