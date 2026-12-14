use core::fmt;

/// Version of the physical-topology discovery contract.
pub const HARDWARE_DISCOVERY_SCHEMA_V1: u8 = 1;

/// Number of fixed component locations the detector reports.
pub const EVIDENCE_ITEM_COUNT: usize = 4;

/// 7-bit `I2C` address of the FUSB302B family.
pub const FUSB302_ADDRESS_7BIT: u8 = 0x22;
/// 7-bit `I2C` address of the HUSB311 input TCPC. Reported as evidence.
pub const HUSB311_ADDRESS_7BIT: u8 = 0x4e;
/// 7-bit `I2C` address of the INA226 at U17.
pub const INA226_U17_ADDRESS_7BIT: u8 = 0x41;

/// Identity the detector concluded at one fixed component location.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvidenceResult {
    Husb311,
    Fusb302b,
    Ina226,
    Absent,
}

impl EvidenceResult {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Husb311 => "husb311",
            Self::Fusb302b => "fusb302b",
            Self::Ina226 => "ina226",
            Self::Absent => "absent",
        }
    }
}

/// One probed component location: the fixed position, the 7-bit address read
/// there, the identity concluded, and how many consecutive reads agreed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiscoveryEvidence {
    pub location: &'static str,
    pub address_7bit: u8,
    pub result: EvidenceResult,
    pub stable_reads: u8,
}

impl DiscoveryEvidence {
    const fn fusb302b(location: &'static str, evidence: Fusb302Evidence) -> Self {
        Self {
            location,
            address_7bit: FUSB302_ADDRESS_7BIT,
            result: if evidence.positive() {
                EvidenceResult::Fusb302b
            } else {
                EvidenceResult::Absent
            },
            stable_reads: evidence.stable_reads,
        }
    }

    const fn husb311(location: &'static str, evidence: Husb311Evidence) -> Self {
        Self {
            location,
            address_7bit: HUSB311_ADDRESS_7BIT,
            result: if evidence.positive() {
                EvidenceResult::Husb311
            } else {
                EvidenceResult::Absent
            },
            stable_reads: evidence.stable_reads,
        }
    }

    const fn ina226(location: &'static str, evidence: Ina226Evidence) -> Self {
        Self {
            location,
            address_7bit: INA226_U17_ADDRESS_7BIT,
            result: if evidence.positive() {
                EvidenceResult::Ina226
            } else {
                EvidenceResult::Absent
            },
            stable_reads: evidence.stable_reads,
        }
    }
}

/// The board profiles understood by this firmware family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HardwareProfile {
    TpsSw,
    TpsFusb,
    TpsHusb,
}

impl HardwareProfile {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TpsSw => "tps-sw",
            Self::TpsFusb => "tps-fusb",
            Self::TpsHusb => "tps-husb",
        }
    }
}

/// Result of comparing the complete positive vectors for both board variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscoveryState {
    Verified(HardwareProfile),
    Unknown,
    Conflicting,
}

impl DiscoveryState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Verified(_) => "verified",
            Self::Unknown => "unknown",
            Self::Conflicting => "conflicting",
        }
    }

    pub const fn detected_profile(self) -> Option<HardwareProfile> {
        match self {
            Self::Verified(profile) => Some(profile),
            Self::Unknown | Self::Conflicting => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileCompatibility {
    Match,
    Mismatch,
    NotVerified,
}

impl ProfileCompatibility {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Match => "match",
            Self::Mismatch => "mismatch",
            Self::NotVerified => "not_verified",
        }
    }
}

/// One read vector for a FUSB302B. A positive result requires an ACK, a family
/// ID in the documented 0x9x range, and repeated stable reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fusb302Evidence {
    pub acknowledged: bool,
    pub family_id: Option<u8>,
    pub stable_reads: u8,
}

impl Fusb302Evidence {
    pub const fn positive(self) -> bool {
        self.acknowledged
            && self.stable_reads >= 2
            && matches!(self.family_id, Some(value) if value & 0xf0 == 0x90)
    }
}

/// One read vector for the Hynetek HUSB311 input TCPC. A positive result
/// requires an ACK, repeated stable reads, and the complete 16-bit vendor and
/// product identity pair. A single high nibble is deliberately never used: the
/// HUSB311 `VENDOR_ID` low byte is `0x99`, whose high nibble `0x9` falls inside
/// the FUSB302B family range and would misreport the part as a FUSB302B.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Husb311Evidence {
    pub acknowledged: bool,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
    pub stable_reads: u8,
}

impl Husb311Evidence {
    /// `VENDOR_ID` of the HUSB311 family, read as a 16-bit register pair.
    pub const VENDOR_ID: u16 = 0x2e99;
    /// `PRODUCT_ID` of the HUSB311 family, read as a 16-bit register pair.
    pub const PRODUCT_ID: u16 = 0x0311;
    pub const EMPTY: Self = Self {
        acknowledged: false,
        vendor_id: None,
        product_id: None,
        stable_reads: 0,
    };

    pub const fn positive(self) -> bool {
        if !self.acknowledged || self.stable_reads < 2 {
            return false;
        }
        match (self.vendor_id, self.product_id) {
            (Some(vendor), Some(product)) => {
                vendor == Self::VENDOR_ID && product == Self::PRODUCT_ID
            }
            _ => false,
        }
    }
}

/// One read vector for the INA226 used only by the TPS-SW topology.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ina226Evidence {
    pub acknowledged: bool,
    pub manufacturer_id: Option<u16>,
    pub die_id: Option<u16>,
    pub stable_reads: u8,
}

impl Ina226Evidence {
    pub const fn positive(self) -> bool {
        if !self.acknowledged || self.stable_reads < 2 {
            return false;
        }
        match (self.manufacturer_id, self.die_id) {
            (Some(manufacturer), Some(die)) => manufacturer == 0x5449 && die == 0x2260,
            _ => false,
        }
    }
}

/// Read-only observations made on the fixed, populated component locations.
/// The detector never scans the bus and never consults writable storage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HardwareDiscoveryV1 {
    pub u10_fusb: Fusb302Evidence,
    /// U10 read as a HUSB311. Only the `tps-husb` population answers here.
    pub u10_husb311: Husb311Evidence,
    pub u11_fusb: Fusb302Evidence,
    pub u17_ina226: Ina226Evidence,
}

impl HardwareDiscoveryV1 {
    pub const fn classify(self) -> DiscoveryState {
        // Each profile owns one complete anchor. A board that answers to more
        // than one anchor carries contradictory evidence and is never resolved
        // into a profile.
        //
        // `tps-fusb`: the FUSB302B pair on U10 and U11.
        let anchor_fusb = self.u10_fusb.positive() && self.u11_fusb.positive();
        // `tps-husb`: the HUSB311 input TCPC on U10 with the FUSB302B source
        // PHY on U11.
        let anchor_husb = self.u10_husb311.positive() && self.u11_fusb.positive();
        // `tps-sw`: U17 alone is not an anchor, because all three variants
        // populate an INA226 at U17. The profile is only admitted when U17
        // answers while U10 carries neither typed input controller and U11
        // carries no FUSB302B source PHY. Requiring U11 matters: without it a
        // typed board whose U10 probe failed (NACK, cold joint, rework) would
        // resolve to
        // `tps-sw` and admit commands for the wrong hardware.
        let anchor_sw = self.u17_ina226.positive()
            && !self.u10_fusb.positive()
            && !self.u10_husb311.positive()
            && !self.u11_fusb.positive();
        match (anchor_fusb, anchor_husb, anchor_sw) {
            (true, false, false) => DiscoveryState::Verified(HardwareProfile::TpsFusb),
            (false, true, false) => DiscoveryState::Verified(HardwareProfile::TpsHusb),
            (false, false, true) => DiscoveryState::Verified(HardwareProfile::TpsSw),
            (false, false, false) => DiscoveryState::Unknown,
            _ => DiscoveryState::Conflicting,
        }
    }

    pub const fn compatibility(self, compiled: HardwareProfile) -> ProfileCompatibility {
        match self.classify() {
            DiscoveryState::Verified(detected) if detected as u8 == compiled as u8 => {
                ProfileCompatibility::Match
            }
            DiscoveryState::Verified(_) => ProfileCompatibility::Mismatch,
            DiscoveryState::Unknown | DiscoveryState::Conflicting => {
                ProfileCompatibility::NotVerified
            }
        }
    }

    /// Every probed location, in a stable order, for audit and reporting.
    ///
    /// The item list is fixed by the population of the three boards. A location
    /// that does not answer reports [`EvidenceResult::Absent`] rather than being
    /// dropped, so a missing vector stays visible instead of implied.
    pub const fn evidence(self) -> [DiscoveryEvidence; EVIDENCE_ITEM_COUNT] {
        [
            DiscoveryEvidence::fusb302b("U10", self.u10_fusb),
            DiscoveryEvidence::husb311("U10", self.u10_husb311),
            DiscoveryEvidence::fusb302b("U11", self.u11_fusb),
            DiscoveryEvidence::ina226("U17", self.u17_ina226),
        ]
    }
}

/// Hardware capabilities are derived from the compiled profile. They are not
/// user configuration, they are intentionally not persisted, and they are never
/// inferred from a detected profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HardwareCapabilities {
    pub dual_fusb302: bool,
    /// The input sink TCPC is a HUSB311, whose policy engine is the MCU.
    pub husb311_input_tcpc: bool,
    pub ina226_input_meter: bool,
    pub fixed_9v_sink: bool,
    pub pd2_5v_source: bool,
    pub source_rp_default: bool,
}

impl HardwareCapabilities {
    pub const fn for_profile(profile: HardwareProfile) -> Self {
        match profile {
            HardwareProfile::TpsSw => Self {
                dual_fusb302: false,
                husb311_input_tcpc: false,
                ina226_input_meter: true,
                fixed_9v_sink: false,
                pd2_5v_source: false,
                source_rp_default: false,
            },
            HardwareProfile::TpsFusb => Self {
                dual_fusb302: true,
                husb311_input_tcpc: false,
                ina226_input_meter: false,
                fixed_9v_sink: true,
                pd2_5v_source: true,
                source_rp_default: true,
            },
            // The `tps-husb` input TCPC is a HUSB311 driven by the MCU TCPM,
            // which negotiates a fixed 9 V / 1 A sink contract. The board has
            // no input meter and no downstream source policy.
            HardwareProfile::TpsHusb => Self {
                dual_fusb302: false,
                husb311_input_tcpc: true,
                ina226_input_meter: false,
                fixed_9v_sink: true,
                pd2_5v_source: false,
                source_rp_default: false,
            },
        }
    }
}

/// Write the common hardware descriptor used by both HTTP and USB JSONL info.
/// The detector state is derived from the observations, so an unknown or
/// conflicting result cannot be mistaken for a board profile, and the reported
/// capabilities come from the compiled profile alone.
pub fn write_hardware_descriptor_json<W: fmt::Write>(
    out: &mut W,
    compiled: HardwareProfile,
    discovery: HardwareDiscoveryV1,
) -> fmt::Result {
    write_hardware_descriptor_json_with_runtime(out, compiled, discovery, None)
}

/// Variant of [`write_hardware_descriptor_json`] that includes runtime memory
/// sizing without creating a second `hardware` object in the response.
pub fn write_hardware_descriptor_json_with_runtime<W: fmt::Write>(
    out: &mut W,
    compiled: HardwareProfile,
    discovery: HardwareDiscoveryV1,
    psram_bytes: Option<usize>,
) -> fmt::Result {
    let state = discovery.classify();
    let compatibility = discovery.compatibility(compiled);
    write!(
        out,
        "{{\"schema\":{},\"compiledProfile\":\"",
        HARDWARE_DISCOVERY_SCHEMA_V1
    )?;
    out.write_str(compiled.as_str())?;
    out.write_str("\",\"discovery\":{\"state\":\"")?;
    out.write_str(state.as_str())?;
    out.write_str("\",\"detectedProfile\":")?;
    match state.detected_profile() {
        Some(profile) => {
            out.write_str("\"")?;
            out.write_str(profile.as_str())?;
            out.write_str("\"")?;
        }
        None => out.write_str("null")?,
    }
    out.write_str(",\"evidence\":[")?;
    for (index, item) in discovery.evidence().iter().enumerate() {
        if index > 0 {
            out.write_str(",")?;
        }
        write!(
            out,
            "{{\"location\":\"{}\",\"address\":\"0x{:02x}\",\"result\":\"{}\",\"stableReads\":{}}}",
            item.location,
            item.address_7bit,
            item.result.as_str(),
            item.stable_reads
        )?;
    }
    out.write_str("]},\"compatibility\":\"")?;
    out.write_str(compatibility.as_str())?;
    out.write_str("\",\"hardwareCapabilities\":{")?;
    let capabilities = HardwareCapabilities::for_profile(compiled);
    write_bool_field(out, "dualFusb302", capabilities.dual_fusb302, true)?;
    write_bool_field(
        out,
        "husb311InputTcpc",
        capabilities.husb311_input_tcpc,
        true,
    )?;
    write_bool_field(
        out,
        "ina226InputMeter",
        capabilities.ina226_input_meter,
        true,
    )?;
    write_bool_field(out, "fixed9vSink", capabilities.fixed_9v_sink, true)?;
    write_bool_field(out, "pd2_5vSource", capabilities.pd2_5v_source, true)?;
    write_bool_field(
        out,
        "sourceRpDefault",
        capabilities.source_rp_default,
        false,
    )?;
    out.write_str(
        "},\"firmwareCapabilities\":{\"safeDiagnostics\":true},\"mcu\":\"ESP32-S3\",\"flash_bytes\":4194304,\"ram_bytes\":524288,\"psram_bytes\":",
    )?;
    match psram_bytes {
        Some(bytes) => write!(out, "{}", bytes)?,
        None => out.write_str("null")?,
    }
    out.write_str("}")
}

fn write_bool_field<W: fmt::Write>(
    out: &mut W,
    name: &str,
    value: bool,
    comma: bool,
) -> fmt::Result {
    out.write_str("\"")?;
    out.write_str(name)?;
    out.write_str("\":")?;
    out.write_str(if value { "true" } else { "false" })?;
    if comma {
        out.write_str(",")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;

    extern crate alloc;

    const FUSB: Fusb302Evidence = Fusb302Evidence {
        acknowledged: true,
        family_id: Some(0x91),
        stable_reads: 2,
    };
    const INA: Ina226Evidence = Ina226Evidence {
        acknowledged: true,
        manufacturer_id: Some(0x5449),
        die_id: Some(0x2260),
        stable_reads: 2,
    };
    const HUSB: Husb311Evidence = Husb311Evidence {
        acknowledged: true,
        vendor_id: Some(Husb311Evidence::VENDOR_ID),
        product_id: Some(Husb311Evidence::PRODUCT_ID),
        stable_reads: 2,
    };

    #[test]
    fn complete_positive_vectors_verify_exactly_one_profile() {
        assert_eq!(
            HardwareDiscoveryV1 {
                u10_fusb: FUSB,
                u11_fusb: FUSB,
                ..HardwareDiscoveryV1::default()
            }
            .classify(),
            DiscoveryState::Verified(HardwareProfile::TpsFusb)
        );
        assert_eq!(
            HardwareDiscoveryV1 {
                u17_ina226: INA,
                ..HardwareDiscoveryV1::default()
            }
            .classify(),
            DiscoveryState::Verified(HardwareProfile::TpsSw)
        );
        assert_eq!(
            HardwareDiscoveryV1 {
                u10_husb311: HUSB,
                u11_fusb: FUSB,
                ..HardwareDiscoveryV1::default()
            }
            .classify(),
            DiscoveryState::Verified(HardwareProfile::TpsHusb)
        );
    }

    #[test]
    fn husb311_input_identity_is_never_read_from_one_byte() {
        // The HUSB311 `VENDOR_ID` low byte is `0x99`, whose high nibble sits in
        // the FUSB302B family range. Even a probe that mis-fires at U10 with a
        // family ID must not turn a HUSB311 board into a verified `tps-fusb`.
        let misreported = HardwareDiscoveryV1 {
            u10_fusb: FUSB,
            u10_husb311: HUSB,
            u11_fusb: FUSB,
            ..HardwareDiscoveryV1::default()
        };
        assert_eq!(misreported.classify(), DiscoveryState::Conflicting);

        // A HUSB311 present without the FUSB302B output anchor stays unverified.
        let input_only = HardwareDiscoveryV1 {
            u10_husb311: HUSB,
            ..HardwareDiscoveryV1::default()
        };
        assert_eq!(input_only.classify(), DiscoveryState::Unknown);

        // A wrong or unstable identity pair is not a positive read.
        let wrong_pair = Husb311Evidence {
            vendor_id: Some(0x2e99),
            product_id: Some(0x0312),
            ..HUSB
        };
        assert!(!wrong_pair.positive());
        let unstable = Husb311Evidence {
            stable_reads: 1,
            ..HUSB
        };
        assert!(!unstable.positive());
    }

    #[test]
    fn partial_or_faulty_vectors_are_unknown() {
        let mut partial = HardwareDiscoveryV1 {
            u10_fusb: FUSB,
            ..HardwareDiscoveryV1::default()
        };
        assert_eq!(partial.classify(), DiscoveryState::Unknown);
        partial.u10_fusb.stable_reads = 1;
        partial.u11_fusb = FUSB;
        assert_eq!(partial.classify(), DiscoveryState::Unknown);
    }

    #[test]
    fn contradictory_input_identities_are_conflicting() {
        // U10 cannot be both a FUSB302B and a HUSB311. Any board answering to
        // both typed inputs is never resolved into a profile.
        assert_eq!(
            HardwareDiscoveryV1 {
                u10_fusb: FUSB,
                u10_husb311: HUSB,
                u11_fusb: FUSB,
                ..HardwareDiscoveryV1::default()
            }
            .classify(),
            DiscoveryState::Conflicting
        );
    }

    #[test]
    fn tps_sw_anchor_requires_an_untyped_input() {
        // Every variant populates an INA226 at U17, so U17 alone must not
        // resolve a profile. The tps-husb population is the case that used to
        // collide: HUSB311 plus INA226 is `tps-husb`, not a contradiction.
        assert_eq!(
            HardwareDiscoveryV1 {
                u10_husb311: HUSB,
                u11_fusb: FUSB,
                u17_ina226: INA,
                ..HardwareDiscoveryV1::default()
            }
            .classify(),
            DiscoveryState::Verified(HardwareProfile::TpsHusb)
        );
        // The same holds for the FUSB302B pair on tps-fusb.
        assert_eq!(
            HardwareDiscoveryV1 {
                u10_fusb: FUSB,
                u11_fusb: FUSB,
                u17_ina226: INA,
                ..HardwareDiscoveryV1::default()
            }
            .classify(),
            DiscoveryState::Verified(HardwareProfile::TpsFusb)
        );
        // Only an untyped U10 admits tps-sw.
        assert_eq!(
            HardwareDiscoveryV1 {
                u17_ina226: INA,
                ..HardwareDiscoveryV1::default()
            }
            .classify(),
            DiscoveryState::Verified(HardwareProfile::TpsSw)
        );
    }

    #[test]
    fn compatibility_only_matches_verified_same_profile() {
        let tps_fusb = HardwareDiscoveryV1 {
            u10_fusb: FUSB,
            u11_fusb: FUSB,
            ..HardwareDiscoveryV1::default()
        };
        assert_eq!(
            tps_fusb.compatibility(HardwareProfile::TpsFusb),
            ProfileCompatibility::Match
        );
        assert_eq!(
            tps_fusb.compatibility(HardwareProfile::TpsSw),
            ProfileCompatibility::Mismatch
        );
        assert_eq!(
            HardwareDiscoveryV1::default().compatibility(HardwareProfile::TpsSw),
            ProfileCompatibility::NotVerified
        );
    }

    #[test]
    fn descriptor_keeps_unknown_profile_explicit() {
        let mut body = String::new();
        write_hardware_descriptor_json(
            &mut body,
            HardwareProfile::TpsFusb,
            HardwareDiscoveryV1::default(),
        )
        .unwrap();
        assert!(body.contains("\"state\":\"unknown\""));
        assert!(body.contains("\"detectedProfile\":null"));
        assert!(body.contains("\"compatibility\":\"not_verified\""));
        assert!(body.contains("\"safeDiagnostics\":true"));
    }

    #[test]
    fn descriptor_reports_capabilities_from_the_compiled_profile_only() {
        // A detected board of another profile must not change the capabilities
        // of the installed image.
        let mismatched = HardwareDiscoveryV1 {
            u17_ina226: INA,
            ..HardwareDiscoveryV1::default()
        };
        let mut body = String::new();
        write_hardware_descriptor_json(&mut body, HardwareProfile::TpsFusb, mismatched).unwrap();
        assert!(body.contains("\"detectedProfile\":\"tps-sw\""));
        assert!(body.contains("\"compatibility\":\"mismatch\""));
        assert!(body.contains("\"dualFusb302\":true"));
        assert!(body.contains("\"husb311InputTcpc\":false"));
        assert!(body.contains("\"pd2_5vSource\":true"));

        let mut unverified = String::new();
        write_hardware_descriptor_json(
            &mut unverified,
            HardwareProfile::TpsFusb,
            HardwareDiscoveryV1::default(),
        )
        .unwrap();
        assert!(unverified.contains("\"dualFusb302\":true"));
    }

    #[test]
    fn descriptor_lists_every_probed_location() {
        let observed = HardwareDiscoveryV1 {
            u10_husb311: HUSB,
            u11_fusb: FUSB,
            ..HardwareDiscoveryV1::default()
        };
        let mut body = String::new();
        write_hardware_descriptor_json(&mut body, HardwareProfile::TpsHusb, observed).unwrap();
        assert!(body.contains("\"compiledProfile\":\"tps-husb\""));
        assert!(body.contains("\"detectedProfile\":\"tps-husb\""));
        assert!(body.contains("\"compatibility\":\"match\""));
        assert!(body.contains("\"husb311InputTcpc\":true"));
        let expected = "\"evidence\":[{\"location\":\"U10\",\"address\":\"0x22\",\"result\":\"absent\",\"stableReads\":0},{\"location\":\"U10\",\"address\":\"0x4e\",\"result\":\"husb311\",\"stableReads\":2},{\"location\":\"U11\",\"address\":\"0x22\",\"result\":\"fusb302b\",\"stableReads\":2},{\"location\":\"U17\",\"address\":\"0x41\",\"result\":\"absent\",\"stableReads\":0}]";
        assert!(body.contains(expected), "{}", body);
    }
}
