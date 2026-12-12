# HUSB311 Rust TCPC Driver

`husb311` is a `no_std` Rust driver for the Hynetek HUSB311 USB Type-C Power
Delivery port controller (TCPC).

The crate provides register-level port-controller control, CC role and pull
configuration, alert and interrupt masking, power and fault status, and USB PD
message transport. It deliberately does not implement USB PD policy, contract
negotiation, or power-path decisions: the attached power-delivery manager
decides which messages to send and when.

The register map follows the USB Type-C Port Controller Interface, so a
power-delivery manager that already drives a TCPC can treat this part the same
way it treats any other.

## Usage

```no_run
use husb311::Husb311;

fn take_bus<I2C: embedded_hal::i2c::I2c>(i2c: I2C) -> I2C {
    let controller = Husb311::with_address(i2c, 0x4e);
    controller.release()
}
```

`Husb311::new` uses the documented 7-bit address `0x4e`.

Confirm the part before configuring it. Read the three 16-bit identity
registers with `identity()` and check `Identity::is_husb311()`: the vendor
identity is a whole 16-bit pair, and the low byte of `VENDOR_ID` is `0x99`,
whose high nibble also appears in unrelated Type-C PHY families.

`init()` writes the vendor soft reset, presents open CC, disables reception,
clears the alert and fault latches, and enables every alert. It does not wait
for initialization: after a soft reset only the registers below `0x10` read
correctly until `PowerStatus::tcpc_initial()` clears.

`RoleControl` selects what each CC pin presents without exposing register bits.
`MessageHeaderInfo` sets the power role, data role, and specification revision
the controller places in transmitted messages, so a Power Delivery 3.0
revision is available to a manager that needs it.

When built with the `async` feature, the same API awaits `embedded-hal-async`
I2C operations:

```ignore
async fn configure<I2C>(i2c: I2C) -> Result<(), husb311::Error<I2C::Error>>
where
    I2C: embedded_hal_async::i2c::I2c,
{
    let mut controller = husb311::Husb311::new(i2c);
    controller.init().await?;
    controller.set_role_control(husb311::RoleControl::SINK).await?;
    Ok(())
}
```

## Packet transport

`transmit` writes the byte count, the message header, and the payload in a
single I2C transaction, because the controller does not start a transfer when
that buffer is written piecemeal. Writing the frame type starts the transfer;
`take_transmit_result` reports the outcome once the transmit alert fires.
`receive` reads only as many bytes as the receive buffer reports.

The buffer holds one frame type, one message header, and seven 32-bit data
objects: a payload of at most 28 bytes, exposed as `PdPacket`. Extended Message
reassembly belongs to a protocol layer.

## Scope

Standard port-controller registers only. The vendor-defined block above `0x80`
is never touched except for the soft reset at `0xA0`, and the read-only
capability registers (`0x24`..`0x29`) are not exposed.

Bit fields the datasheet marks *not supported* are not modelled, because a
reader of such a field would report a state the hardware never produces. That
covers the VBUS-fault and discharge controls in `POWER_CONTROL`, every
`FAULT_STATUS` bit except `I2C_ERROR`, the sink/source VBUS and debug-accessory
bits in `POWER_STATUS`, two of the six maskable power-status changes, and the
voltage alarms. The `CC_STATUS` levels are decoded only together with the pull
this port presents, because the datasheet gives the same two-bit field a
different meaning per role.

Two things this crate does are not in the datasheet's register table. The
comparator description states that VBUS-present detection is enabled through a
vendor register at `0x90`, which the driver never writes; and the soft reset at
`0xA0` is not documented in this datasheet at all. The soft reset is taken from
other HUSB311 implementations and is the only vendor-block write the driver
makes.

## Features

- Default: synchronous `embedded-hal` 1.0 I2C API.
- `async`: compile-time replacement with the equivalent `embedded-hal-async`
  I2C API.
- `defmt`: derives `defmt::Format` on public identity, status, configuration,
  packet, and error types.

The crate supports Rust 1.85 and newer.

## License

Licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
