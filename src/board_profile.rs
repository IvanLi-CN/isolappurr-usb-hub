use isolapurr_firmware_core::hardware_discovery::HardwareProfile;

pub const COMPILED_PROFILE: HardwareProfile = if cfg!(feature = "board_tps_sw") {
    HardwareProfile::TpsSw
} else if cfg!(feature = "board_tps_husb") {
    HardwareProfile::TpsHusb
} else {
    HardwareProfile::TpsFusb
};

// The compiled profile is the only source of an image's hardware capabilities,
// so the build-time name and the typed constant must never disagree.
const _: () = assert!(matches!(
    (COMPILED_PROFILE, COMPILED_PROFILE_NAME.as_bytes()),
    (HardwareProfile::TpsSw, b"tps-sw")
        | (HardwareProfile::TpsFusb, b"tps-fusb")
        | (HardwareProfile::TpsHusb, b"tps-husb")
));

pub const COMPILED_PROFILE_NAME: &str = env!("USB_HUB_COMPILED_PROFILE");

// The reset-to-application safety order is not modelled here: the runtimes perform it inline,
// so a constant nothing consumes would only suggest the order is enforced. The required order is
// stated by `docs/specs/tps-fusb-firmware-hardware-discovery/SPEC.md` under "Common Safe Startup".
