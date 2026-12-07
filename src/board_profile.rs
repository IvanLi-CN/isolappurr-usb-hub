use isolapurr_firmware_core::hardware_discovery::HardwareProfile;

pub const COMPILED_PROFILE: HardwareProfile = if cfg!(feature = "board_tps_sw") {
    HardwareProfile::TpsSw
} else {
    HardwareProfile::TpsFusb
};

pub const COMPILED_PROFILE_NAME: &str = env!("USB_HUB_COMPILED_PROFILE");

// The reset-to-application safety order is not modelled here: the runtimes perform it inline,
// so a constant nothing consumes would only suggest the order is enforced. The required order is
// stated by `docs/specs/tps-fusb-firmware-hardware-discovery/SPEC.md` under "Common Safe Startup".
