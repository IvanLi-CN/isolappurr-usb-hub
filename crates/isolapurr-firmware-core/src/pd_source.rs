//! Fixed-PDO USB-PD Source policy and wire-format helpers for `tps-husb`.

const FIXED_PDO_VOLTAGES_MV: [u16; 5] = [5_000, 9_000, 12_000, 15_000, 20_000];
const MAX_CURRENT_MA_5A: u16 = 5_000;
const CABLE_CURRENT_3A_MA: u16 = 3_000;
const BOARD_CONSERVATIVE_MAX_CURRENT_MA: u16 = 3_000;
const BOARD_CONVERSION_EFFICIENCY_PERCENT: u32 = 80;
const BOARD_SYSTEM_RESERVE_MW: u32 = 1_000;
const BOARD_MIN_OUTPUT_BUDGET_MW: u32 = 200;
const SOURCE_RAMP_STEP_MV: u16 = 2_000;
pub const SOURCE_RAMP_STEP_DELAY_MS: u64 = 5;
pub const PD_SRC_TRANSITION_WAIT_MS: u64 = 30;
pub const PD_SRC_SETTLE_MAX_MS: u64 = 275;
pub const PD_SRC_READY_MAX_MS: u64 = 285;
pub const PD_SRC_TRANS_REQ_MAX_MS: u64 = 325;
pub const PD_SRC_SENDER_RESPONSE_MAX_MS: u64 = 30;
pub const PD_SRC_SEND_SOURCE_CAP_MS: u64 = 150;
pub const PD_SRC_CAPS_RETRY_MAX: u8 = 3;
pub const PD_DATA_SOURCE_CAPABILITIES: u8 = 1;
pub const PD_DATA_REQUEST: u8 = 2;
pub const PD_CONTROL_ACCEPT: u8 = 3;
pub const PD_CONTROL_REJECT: u8 = 4;
pub const PD_CONTROL_PS_RDY: u8 = 6;
pub const PD_CONTROL_GET_SOURCE_CAP: u8 = 7;
pub const PD_CONTROL_SOFT_RESET: u8 = 13;
const PDO_CURRENT_STEP_MA: u16 = 10;
const PDO_VOLTAGE_STEP_MV: u16 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedPdo {
    pub voltage_mv: u16,
    pub max_current_ma: u16,
}
impl FixedPdo {
    pub const fn new(voltage_mv: u16, max_current_ma: u16) -> Self {
        Self {
            voltage_mv,
            max_current_ma,
        }
    }
    pub const fn raw(self) -> u32 {
        ((self.voltage_mv / PDO_VOLTAGE_STEP_MV) as u32) << 10
            | (self.max_current_ma / PDO_CURRENT_STEP_MA) as u32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedPdoSet {
    entries: [FixedPdo; 5],
}
impl FixedPdoSet {
    /// Build the Fixed PDO set for a cable limit and a conservative output
    /// power budget. The advertised current per voltage is bounded by the
    /// cable/port limit and by `available_power_mw / voltage`.
    ///
    /// Callers that need every PDO to be non-zero must reject budgets below
    /// the board minimum before calling this constructor;
    /// [`SourcePolicy::new_with_power_budget`] enforces that.
    pub const fn for_power_budget_mw(max_current_ma: u16, available_power_mw: u32) -> Self {
        let cable_power_mw = max_current_ma as u32 * 20;
        let max_power_mw = if available_power_mw < cable_power_mw {
            available_power_mw
        } else {
            cable_power_mw
        };
        let mut entries = [FixedPdo::new(0, 0); 5];
        let mut index = 0;
        while index < FIXED_PDO_VOLTAGES_MV.len() {
            let voltage_mv = FIXED_PDO_VOLTAGES_MV[index];
            let power_limited_ma = (max_power_mw * 1_000 / voltage_mv as u32) as u16;
            let current_ma = if power_limited_ma < max_current_ma {
                power_limited_ma
            } else {
                max_current_ma
            };
            entries[index] = FixedPdo::new(
                voltage_mv,
                current_ma / PDO_CURRENT_STEP_MA * PDO_CURRENT_STEP_MA,
            );
            index += 1;
        }
        Self { entries }
    }
    pub const fn get(self, index: usize) -> Option<FixedPdo> {
        if index < self.entries.len() {
            Some(self.entries[index])
        } else {
            Option::None
        }
    }
    pub const fn entries(self) -> [FixedPdo; 5] {
        self.entries
    }
    pub fn encode(self) -> [u8; 20] {
        let mut payload = [0u8; 20];
        for (index, pdo) in self.entries.iter().enumerate() {
            payload[index * 4..index * 4 + 4].copy_from_slice(&pdo.raw().to_le_bytes());
        }
        payload
    }
}

/// Convert the input PD contract into the conservative first-stage output
/// budget. Returns `None` when the resulting budget is below the minimum
/// usable output budget.
pub fn input_power_budget_mw(input_voltage_mv: u32, input_current_ma: u32) -> Option<u32> {
    let input_mw = input_voltage_mv.saturating_mul(input_current_ma) / 1_000;
    let converted_mw = input_mw.saturating_mul(BOARD_CONVERSION_EFFICIENCY_PERCENT) / 100;
    let budget_mw = converted_mw.saturating_sub(BOARD_SYSTEM_RESERVE_MW);
    (budget_mw >= BOARD_MIN_OUTPUT_BUDGET_MW).then_some(budget_mw)
}

/// PD vSrcNew static window: 95%-105% of the negotiated Fixed PDO voltage.
pub fn rail_within_contract(rail_mv: u16, target_mv: u16) -> bool {
    let lower = (target_mv as u32 * 95) / 100;
    let upper = (target_mv as u32 * 105) / 100;
    (rail_mv as u32) >= lower && (rail_mv as u32) <= upper
}

/// Replace the stored INA226 rail sample with the latest read. A failed read
/// must clear the previous successful sample so stale data cannot confirm VBUS.
pub fn update_rail_sample(sample: &mut Option<u16>, result: Result<u16, ()>) {
    *sample = result.ok();
}

/// Accept the 5 V startup only when the latest INA226 sample is inside the
/// PD vSrcNew window for 5 V.
pub fn last_rail_sample_accepts_5v(sample: Option<u16>) -> bool {
    matches!(sample, Some(millivolts) if rail_within_contract(millivolts, 5_000))
}

/// Gate PS_RDY on VBUS confirmation and both PD transition deadlines.
pub const fn power_ready_within_deadlines(
    vbus_ready: bool,
    ready_elapsed_ms: u64,
    ps_rdy_elapsed_ms: u64,
) -> bool {
    vbus_ready
        && ready_elapsed_ms < PD_SRC_READY_MAX_MS
        && ps_rdy_elapsed_ms < PD_SRC_TRANS_REQ_MAX_MS
}

/// Extract the Cable VDO from a SOP' Discover Identity ACK payload.
/// PD2.0 (Discover Identity ECN) and PD3.x cables return at least five data
/// objects (20 bytes): VDM Header, ID Header, Cert Stat, Product VDO, then
/// Cable VDO at index 4. Active PD3.x cables may append Cable VDO 2 (24
/// bytes); Cable VDO 1 remains at index 4.
pub fn cable_vdo_from_discover_identity(payload: &[u8]) -> Option<u32> {
    if payload.len() < 20 {
        return None;
    }
    Some(u32::from_le_bytes([
        payload[16],
        payload[17],
        payload[18],
        payload[19],
    ]))
}

/// Decode the advertised cable current from the SOP' Cable VDO. A 5 A SOP'
/// cable reports 5 A; otherwise a responding cable is limited to 3 A or is
/// reported as unmarked (0).
pub fn cable_current_ma(cable_vdo: Option<u32>) -> u16 {
    match cable_vdo {
        Some(vdo) if ((vdo >> 5) & 0x3) == 2 => MAX_CURRENT_MA_5A,
        Some(_) => CABLE_CURRENT_3A_MA,
        None => 0,
    }
}

/// Apply the conservative first-stage board cap to a discovered cable limit.
/// The first-stage profile caps every PDO at 3 A regardless of cable rating;
/// 5 A advertising is a later board-qualification profile.
pub fn board_max_current_ma() -> u16 {
    BOARD_CONSERVATIVE_MAX_CURRENT_MA
}

/// Return the next intermediate setpoint for a large upward voltage change.
/// `None` means the final target can be applied directly.
pub fn next_ramp_setpoint_mv(current_mv: u16, target_mv: u16) -> Option<u16> {
    let next = current_mv.saturating_add(SOURCE_RAMP_STEP_MV);
    (target_mv > next).then_some(next)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceRequest {
    pub object_position: u8,
    pub operating_current_ma: u16,
    pub max_operating_current_ma: u16,
    pub capability_mismatch: bool,
    pub giveback: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestDecodeError {
    InvalidPayloadLength,
    InvalidObjectPosition,
}
pub fn decode_request(payload: &[u8]) -> Result<SourceRequest, RequestDecodeError> {
    if payload.len() != 4 {
        return Err(RequestDecodeError::InvalidPayloadLength);
    }
    let raw = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
    let object_position = ((raw >> 28) & 0x0f) as u8;
    if object_position == 0 || object_position > 7 {
        return Err(RequestDecodeError::InvalidObjectPosition);
    }
    Ok(SourceRequest {
        object_position,
        operating_current_ma: ((raw >> 10) & 0x03ff) as u16 * PDO_CURRENT_STEP_MA,
        max_operating_current_ma: (raw & 0x03ff) as u16 * PDO_CURRENT_STEP_MA,
        capability_mismatch: raw & (1 << 26) != 0,
        giveback: raw & (1 << 27) != 0,
    })
}

/// Build a SOP PD2 Source/DFP message header.
pub const fn source_header(message_type: u8, message_id: u8, data_objects: u8) -> u16 {
    (message_type as u16 & 0x1f)
        | (1 << 5)
        | (1 << 6)
        | (1 << 8)
        | ((message_id as u16 & 0x7) << 9)
        | ((data_objects as u16 & 0x7) << 12)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceState {
    Detached,
    Prepare5V,
    AdvertiseCapabilities,
    WaitAccept,
    ConfigurePower,
    WaitPowerReady,
    Ready,
    /// Terminal for this policy instance; the runtime builds a fresh policy for
    /// the next session after an external-VBUS fault.
    Fault,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceEvent {
    Attach { external_vbus: bool },
    VbusValid,
    Request(SourceRequest),
    AcceptSent,
    PowerConfigured,
    PowerReady,
    SoftReset,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceAction {
    EnableVbus5V,
    SendSourceCapabilities,
    AcceptSoftReset,
    SendAccept,
    SendReject,
    ConfigureOutput { voltage_mv: u16, current_ma: u16 },
    SendPsRdy,
    None,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourcePolicy {
    state: SourceState,
    capabilities: FixedPdoSet,
    pending_contract: Option<FixedPdo>,
}
impl SourcePolicy {
    pub const fn new_with_power_budget(
        max_current_ma: u16,
        available_power_mw: u32,
    ) -> Option<Self> {
        if available_power_mw < BOARD_MIN_OUTPUT_BUDGET_MW {
            return Option::None;
        }
        Some(Self {
            state: SourceState::Detached,
            capabilities: FixedPdoSet::for_power_budget_mw(max_current_ma, available_power_mw),
            pending_contract: Option::None,
        })
    }
    pub const fn state(self) -> SourceState {
        self.state
    }
    pub const fn capabilities(self) -> FixedPdoSet {
        self.capabilities
    }
    pub const fn handle(&mut self, event: SourceEvent) -> SourceAction {
        use SourceAction::*;
        use SourceState::*;
        match (self.state, event) {
            (
                Detached,
                SourceEvent::Attach {
                    external_vbus: true,
                },
            ) => {
                self.state = Fault;
                None
            }
            (
                Detached,
                SourceEvent::Attach {
                    external_vbus: false,
                },
            ) => {
                self.state = Prepare5V;
                self.pending_contract = Option::None;
                EnableVbus5V
            }
            (Prepare5V, SourceEvent::VbusValid) => {
                self.state = AdvertiseCapabilities;
                SendSourceCapabilities
            }
            (AdvertiseCapabilities, SourceEvent::Request(request))
            | (Ready, SourceEvent::Request(request)) => {
                let Some(index) = request.object_position.checked_sub(1) else {
                    return SendReject;
                };
                let Some(pdo) = self.capabilities.get(index as usize) else {
                    return SendReject;
                };
                if request.operating_current_ma == 0
                    || request.operating_current_ma > pdo.max_current_ma
                {
                    return SendReject;
                }
                if request.giveback {
                    // GiveBack=1 repurposes the low 10 bits as the Minimum
                    // Operating Current, which must not exceed the requested
                    // Operating Current.
                    if request.max_operating_current_ma > request.operating_current_ma {
                        return SendReject;
                    }
                } else if request.max_operating_current_ma < request.operating_current_ma
                    || (!request.capability_mismatch
                        && request.max_operating_current_ma > pdo.max_current_ma)
                {
                    return SendReject;
                }
                self.pending_contract =
                    Some(FixedPdo::new(pdo.voltage_mv, request.operating_current_ma));
                self.state = WaitAccept;
                SendAccept
            }
            (WaitAccept, SourceEvent::AcceptSent) => {
                let Some(contract) = self.pending_contract else {
                    self.state = Fault;
                    return None;
                };
                self.state = ConfigurePower;
                ConfigureOutput {
                    voltage_mv: contract.voltage_mv,
                    current_ma: contract.max_current_ma,
                }
            }
            (ConfigurePower, SourceEvent::PowerConfigured) => {
                self.state = WaitPowerReady;
                None
            }
            (WaitPowerReady, SourceEvent::PowerReady) => {
                self.state = Ready;
                SendPsRdy
            }
            (_, SourceEvent::SoftReset) if !matches!(self.state, Detached | Fault) => {
                self.state = AdvertiseCapabilities;
                self.pending_contract = Option::None;
                AcceptSoftReset
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_pdos() -> FixedPdoSet {
        FixedPdoSet::for_power_budget_mw(
            BOARD_CONSERVATIVE_MAX_CURRENT_MA,
            BOARD_CONSERVATIVE_MAX_CURRENT_MA as u32 * 20,
        )
    }

    fn default_policy() -> SourcePolicy {
        SourcePolicy::new_with_power_budget(
            BOARD_CONSERVATIVE_MAX_CURRENT_MA,
            BOARD_CONSERVATIVE_MAX_CURRENT_MA as u32 * 20,
        )
        .unwrap()
    }

    #[test]
    fn initial_pdos_cover_required_voltages_and_power_cap() {
        let pdos = default_pdos();
        let expected = [
            FixedPdo::new(5000, 3000),
            FixedPdo::new(9000, 3000),
            FixedPdo::new(12000, 3000),
            FixedPdo::new(15000, 3000),
            FixedPdo::new(20000, 3000),
        ];
        assert_eq!(pdos.entries(), expected);
        assert!(
            pdos.entries()
                .iter()
                .all(|p| p.voltage_mv as u32 * p.max_current_ma as u32 <= 60_000_000)
        );
    }
    #[test]
    fn fixed_pdo_wire_encoding_uses_pd_units() {
        let payload = default_pdos().encode();
        let raw = [
            0x0001_912c,
            0x0002_d12c,
            0x0003_c12c,
            0x0004_b12c,
            0x0006_412c,
        ];
        for (i, e) in raw.into_iter().enumerate() {
            assert_eq!(
                u32::from_le_bytes(payload[i * 4..i * 4 + 4].try_into().unwrap()),
                e
            );
        }
    }
    #[test]
    fn source_capabilities_header_is_pd20_source_dfp_with_five_objects() {
        let header = source_header(PD_DATA_SOURCE_CAPABILITIES, 0, 5);
        assert_eq!(header, 0x5161);
        assert_eq!((header >> 6) & 0b11, 0b01);
        assert_ne!(header & (1 << 8), 0);
        assert_ne!(header & (1 << 5), 0);
    }

    #[test]
    fn request_parser_rejects_invalid_shape_and_decodes_fields() {
        assert_eq!(
            decode_request(&[0; 3]),
            Err(RequestDecodeError::InvalidPayloadLength)
        );
        let raw = (2u32 << 28) | (150u32 << 10) | 200u32;
        let r = decode_request(&raw.to_le_bytes()).unwrap();
        assert_eq!(r.object_position, 2);
        assert_eq!(r.operating_current_ma, 1500);
        assert_eq!(r.max_operating_current_ma, 2000);
        assert!(!r.capability_mismatch);
        assert!(!r.giveback);
    }
    #[test]
    fn accept_precedes_power_configuration_and_ps_rdy_follows_stable_power() {
        let mut p = default_policy();
        assert_eq!(
            p.handle(SourceEvent::Attach {
                external_vbus: false
            }),
            SourceAction::EnableVbus5V
        );
        assert_eq!(
            p.handle(SourceEvent::VbusValid),
            SourceAction::SendSourceCapabilities
        );
        assert_eq!(
            p.handle(SourceEvent::Request(SourceRequest {
                object_position: 2,
                operating_current_ma: 1500,
                max_operating_current_ma: 1500,
                capability_mismatch: false,
                giveback: false
            })),
            SourceAction::SendAccept
        );
        assert_eq!(p.state(), SourceState::WaitAccept);
        assert_eq!(
            p.handle(SourceEvent::AcceptSent),
            SourceAction::ConfigureOutput {
                voltage_mv: 9000,
                current_ma: 1500
            }
        );
        assert_eq!(p.handle(SourceEvent::PowerConfigured), SourceAction::None);
        assert_eq!(p.state(), SourceState::WaitPowerReady);
        assert_eq!(p.handle(SourceEvent::PowerReady), SourceAction::SendPsRdy);
        assert_eq!(p.state(), SourceState::Ready);
    }
    #[test]
    fn external_vbus_and_invalid_rdo_are_not_accepted() {
        let mut p = default_policy();
        assert_eq!(
            p.handle(SourceEvent::Attach {
                external_vbus: true
            }),
            SourceAction::None
        );
        assert_eq!(p.state(), SourceState::Fault);
        let mut p = default_policy();
        p.handle(SourceEvent::Attach {
            external_vbus: false,
        });
        p.handle(SourceEvent::VbusValid);
        assert_eq!(
            p.handle(SourceEvent::Request(SourceRequest {
                object_position: 6,
                operating_current_ma: 500,
                max_operating_current_ma: 500,
                capability_mismatch: false,
                giveback: false
            })),
            SourceAction::SendReject
        );
        assert_eq!(p.state(), SourceState::AdvertiseCapabilities);
    }
    #[test]
    fn five_amp_cable_capabilities_cover_100w() {
        let pdos = FixedPdoSet::for_power_budget_mw(MAX_CURRENT_MA_5A, 100_000);
        assert_eq!(
            pdos.entries(),
            [
                FixedPdo::new(5000, 5000),
                FixedPdo::new(9000, 5000),
                FixedPdo::new(12000, 5000),
                FixedPdo::new(15000, 5000),
                FixedPdo::new(20000, 5000),
            ]
        );
        assert_eq!(pdos.get(4).unwrap().raw(), 0x0006_41f4);
    }
    #[test]
    fn five_amp_policy_accepts_five_amp_request() {
        let mut p = SourcePolicy::new_with_power_budget(MAX_CURRENT_MA_5A, 100_000).unwrap();
        p.handle(SourceEvent::Attach {
            external_vbus: false,
        });
        p.handle(SourceEvent::VbusValid);
        assert_eq!(
            p.handle(SourceEvent::Request(SourceRequest {
                object_position: 5,
                operating_current_ma: 5000,
                max_operating_current_ma: 5000,
                capability_mismatch: false,
                giveback: false,
            })),
            SourceAction::SendAccept
        );
        assert_eq!(
            p.handle(SourceEvent::AcceptSent),
            SourceAction::ConfigureOutput {
                voltage_mv: 20000,
                current_ma: 5000,
            }
        );
    }

    #[test]
    fn request_rejects_max_current_above_pdo_and_zero_object_position() {
        let mut p = default_policy();
        p.handle(SourceEvent::Attach {
            external_vbus: false,
        });
        p.handle(SourceEvent::VbusValid);
        assert_eq!(
            p.handle(SourceEvent::Request(SourceRequest {
                object_position: 2,
                operating_current_ma: 1000,
                max_operating_current_ma: 3100,
                capability_mismatch: false,
                giveback: false,
            })),
            SourceAction::SendReject
        );
        assert_eq!(
            p.handle(SourceEvent::Request(SourceRequest {
                object_position: 0,
                operating_current_ma: 1000,
                max_operating_current_ma: 1000,
                capability_mismatch: false,
                giveback: false,
            })),
            SourceAction::SendReject
        );
        assert_eq!(p.state(), SourceState::AdvertiseCapabilities);
    }

    #[test]
    fn soft_reset_clears_pending_contract_and_returns_to_advertise() {
        let mut p = default_policy();
        p.handle(SourceEvent::Attach {
            external_vbus: false,
        });
        p.handle(SourceEvent::VbusValid);
        p.handle(SourceEvent::Request(SourceRequest {
            object_position: 2,
            operating_current_ma: 1_500,
            max_operating_current_ma: 1_500,
            capability_mismatch: false,
            giveback: false,
        }));
        p.handle(SourceEvent::AcceptSent);
        p.handle(SourceEvent::PowerConfigured);
        assert_eq!(p.handle(SourceEvent::PowerReady), SourceAction::SendPsRdy);
        assert_eq!(p.state(), SourceState::Ready);
        assert_eq!(p.pending_contract, Some(FixedPdo::new(9_000, 1_500)));
        assert_eq!(
            p.handle(SourceEvent::SoftReset),
            SourceAction::AcceptSoftReset
        );
        assert_eq!(p.state(), SourceState::AdvertiseCapabilities);
        assert_eq!(p.pending_contract, None);
    }

    #[test]
    fn ready_request_renegotiates_contract() {
        let mut p = default_policy();
        p.handle(SourceEvent::Attach {
            external_vbus: false,
        });
        p.handle(SourceEvent::VbusValid);
        p.handle(SourceEvent::Request(SourceRequest {
            object_position: 2,
            operating_current_ma: 1_500,
            max_operating_current_ma: 1_500,
            capability_mismatch: false,
            giveback: false,
        }));
        p.handle(SourceEvent::AcceptSent);
        p.handle(SourceEvent::PowerConfigured);
        p.handle(SourceEvent::PowerReady);
        assert_eq!(
            p.handle(SourceEvent::Request(SourceRequest {
                object_position: 3,
                operating_current_ma: 1_000,
                max_operating_current_ma: 1_000,
                capability_mismatch: false,
                giveback: false,
            })),
            SourceAction::SendAccept
        );
        assert_eq!(p.state(), SourceState::WaitAccept);
        assert_eq!(p.pending_contract, Some(FixedPdo::new(12_000, 1_000)));
        assert_eq!(
            p.handle(SourceEvent::AcceptSent),
            SourceAction::ConfigureOutput {
                voltage_mv: 12_000,
                current_ma: 1_000,
            }
        );
    }

    fn advertising_policy() -> SourcePolicy {
        let mut p = default_policy();
        p.handle(SourceEvent::Attach {
            external_vbus: false,
        });
        p.handle(SourceEvent::VbusValid);
        p
    }

    #[test]
    fn capability_mismatch_allows_max_above_pdo_and_contract_uses_operating_current() {
        let mut p = advertising_policy();
        assert_eq!(
            p.handle(SourceEvent::Request(SourceRequest {
                object_position: 2,
                operating_current_ma: 1_000,
                max_operating_current_ma: 3_100,
                capability_mismatch: true,
                giveback: false,
            })),
            SourceAction::SendAccept
        );
        assert_eq!(p.pending_contract, Some(FixedPdo::new(9_000, 1_000)));
        assert_eq!(
            p.handle(SourceEvent::AcceptSent),
            SourceAction::ConfigureOutput {
                voltage_mv: 9_000,
                current_ma: 1_000,
            }
        );
    }

    #[test]
    fn giveback_uses_minimum_operating_current_and_rejects_inverted_window() {
        let mut p = advertising_policy();
        assert_eq!(
            p.handle(SourceEvent::Request(SourceRequest {
                object_position: 2,
                operating_current_ma: 1_000,
                max_operating_current_ma: 500,
                capability_mismatch: false,
                giveback: true,
            })),
            SourceAction::SendAccept
        );
        assert_eq!(p.pending_contract, Some(FixedPdo::new(9_000, 1_000)));

        let mut p = advertising_policy();
        assert_eq!(
            p.handle(SourceEvent::Request(SourceRequest {
                object_position: 2,
                operating_current_ma: 1_000,
                max_operating_current_ma: 1_500,
                capability_mismatch: false,
                giveback: true,
            })),
            SourceAction::SendReject
        );
        assert_eq!(p.state(), SourceState::AdvertiseCapabilities);
    }

    #[test]
    fn request_rejects_invalid_window_without_capability_mismatch_and_decode_rejects_invalid_position()
     {
        let mut p = advertising_policy();
        for request in [
            SourceRequest {
                object_position: 2,
                operating_current_ma: 1_000,
                max_operating_current_ma: 3_100,
                capability_mismatch: false,
                giveback: false,
            },
            SourceRequest {
                object_position: 2,
                operating_current_ma: 1_000,
                max_operating_current_ma: 900,
                capability_mismatch: false,
                giveback: false,
            },
            SourceRequest {
                object_position: 2,
                operating_current_ma: 0,
                max_operating_current_ma: 0,
                capability_mismatch: false,
                giveback: false,
            },
        ] {
            assert_eq!(
                p.handle(SourceEvent::Request(request)),
                SourceAction::SendReject
            );
            assert_eq!(p.state(), SourceState::AdvertiseCapabilities);
        }
        assert_eq!(
            decode_request(&0u32.to_le_bytes()),
            Err(RequestDecodeError::InvalidObjectPosition)
        );
        assert_eq!(
            decode_request(&(8u32 << 28).to_le_bytes()),
            Err(RequestDecodeError::InvalidObjectPosition)
        );
    }

    #[test]
    fn decode_request_flags_are_preserved_and_accepted() {
        let base = (2u32 << 28) | (100u32 << 10) | 100u32;
        for (flag, name) in [
            (1u32 << 26, "capability_mismatch"),
            (1u32 << 27, "giveback"),
        ] {
            let request = decode_request(&(base | flag).to_le_bytes()).unwrap();
            assert_eq!(request.object_position, 2, "{name}");
            assert_eq!(request.operating_current_ma, 1000, "{name}");
            assert_eq!(request.max_operating_current_ma, 1000, "{name}");
            assert_eq!(request.capability_mismatch, flag == (1 << 26), "{name}");
            assert_eq!(request.giveback, flag == (1 << 27), "{name}");
            let mut p = advertising_policy();
            assert_eq!(
                p.handle(SourceEvent::Request(request)),
                SourceAction::SendAccept,
                "{name}"
            );
            assert_eq!(p.pending_contract, Some(FixedPdo::new(9_000, 1_000)));
        }
    }

    #[test]
    fn power_budget_caps_each_fixed_pdo_current() {
        let pdos = FixedPdoSet::for_power_budget_mw(MAX_CURRENT_MA_5A, 6_200);
        assert_eq!(
            pdos.entries(),
            [
                FixedPdo::new(5000, 1240),
                FixedPdo::new(9000, 680),
                FixedPdo::new(12000, 510),
                FixedPdo::new(15000, 410),
                FixedPdo::new(20000, 310),
            ]
        );
        let mut p = SourcePolicy::new_with_power_budget(MAX_CURRENT_MA_5A, 6_200).unwrap();
        p.handle(SourceEvent::Attach {
            external_vbus: false,
        });
        p.handle(SourceEvent::VbusValid);
        assert_eq!(
            p.handle(SourceEvent::Request(SourceRequest {
                object_position: 5,
                operating_current_ma: 500,
                max_operating_current_ma: 500,
                capability_mismatch: false,
                giveback: false,
            })),
            SourceAction::SendReject
        );
        assert_eq!(
            p.handle(SourceEvent::Request(SourceRequest {
                object_position: 5,
                operating_current_ma: 300,
                max_operating_current_ma: 300,
                capability_mismatch: false,
                giveback: false,
            })),
            SourceAction::SendAccept
        );
    }

    #[test]
    fn input_budget_applies_efficiency_reserve_and_minimum() {
        assert_eq!(input_power_budget_mw(9_000, 1_000), Some(6_200));
        assert_eq!(input_power_budget_mw(5_000, 100), None);
        assert_eq!(input_power_budget_mw(5_000, 299), None);
        assert_eq!(input_power_budget_mw(5_000, 300), Some(200));
        assert_eq!(SourcePolicy::new_with_power_budget(3_000, 199), None);
        let p = SourcePolicy::new_with_power_budget(3_000, 200).unwrap();
        assert!(
            p.capabilities()
                .entries()
                .iter()
                .all(|pdo| pdo.max_current_ma >= 10)
        );
        assert_eq!(input_power_budget_mw(0, 0), None);
        assert_eq!(input_power_budget_mw(20_000, 5_000), Some(79_000));
    }

    #[test]
    fn failed_rail_read_clears_previous_sample() {
        let mut sample = Some(5_000);
        update_rail_sample(&mut sample, Err(()));
        assert_eq!(sample, None);
        assert!(!last_rail_sample_accepts_5v(sample));
        update_rail_sample(&mut sample, Ok(5_000));
        assert_eq!(sample, Some(5_000));
        assert!(last_rail_sample_accepts_5v(sample));
    }

    #[test]
    fn power_ready_gate_requires_vbus_and_both_deadlines() {
        assert!(power_ready_within_deadlines(true, 284, 324));
        assert!(!power_ready_within_deadlines(true, 285, 324));
        assert!(!power_ready_within_deadlines(true, 284, 325));
        assert!(!power_ready_within_deadlines(false, 0, 0));
    }

    #[test]
    fn rail_window_includes_95_to_105_percent() {
        assert!(rail_within_contract(4_750, 5_000));
        assert!(!rail_within_contract(4_749, 5_000));
        assert!(rail_within_contract(5_250, 5_000));
        assert!(!rail_within_contract(5_251, 5_000));
        assert!(rail_within_contract(19_000, 20_000));
        assert!(rail_within_contract(21_000, 20_000));
        assert!(!rail_within_contract(18_999, 20_000));
        assert!(!rail_within_contract(21_001, 20_000));
    }

    #[test]
    fn cable_vdo_parsing_requires_cable_vdo_at_index_four() {
        let mut pd2 = [0u8; 20];
        pd2[12..16].copy_from_slice(&0xdead_beefu32.to_le_bytes());
        pd2[16..20].copy_from_slice(&0x0008_0050u32.to_le_bytes());
        assert_eq!(cable_vdo_from_discover_identity(&pd2), Some(0x0008_0050));
        let mut active = [0u8; 24];
        active[12..16].copy_from_slice(&0xdead_beefu32.to_le_bytes());
        active[16..20].copy_from_slice(&0x0008_0050u32.to_le_bytes());
        active[20..24].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        assert_eq!(cable_vdo_from_discover_identity(&active), Some(0x0008_0050));
        let mut short = [0u8; 16];
        short[12..16].copy_from_slice(&0x0008_0050u32.to_le_bytes());
        assert_eq!(cable_vdo_from_discover_identity(&short), None);
        assert_eq!(cable_vdo_from_discover_identity(&[0u8; 19]), None);
    }

    #[test]
    fn cable_current_uses_cable_vdo_current_bits() {
        let five_amp_vdo = 2u32 << 5;
        let three_amp_vdo = 1u32 << 5;
        assert_eq!(cable_current_ma(None), 0);
        assert_eq!(cable_current_ma(Some(five_amp_vdo)), 5_000);
        assert_eq!(cable_current_ma(Some(three_amp_vdo)), 3_000);
        assert_eq!(board_max_current_ma(), 3_000);
    }

    #[test]
    fn ramp_steps_in_2v_increments_only_for_large_upward_changes() {
        assert_eq!(next_ramp_setpoint_mv(5_000, 20_000), Some(7_000));
        assert_eq!(next_ramp_setpoint_mv(19_000, 20_000), None);
        assert_eq!(next_ramp_setpoint_mv(5_000, 9_000), Some(7_000));
        assert_eq!(next_ramp_setpoint_mv(7_000, 9_000), None);
        assert_eq!(next_ramp_setpoint_mv(12_000, 15_000), Some(14_000));
        assert_eq!(next_ramp_setpoint_mv(20_000, 5_000), None);
        assert_eq!(next_ramp_setpoint_mv(20_000, 20_000), None);
    }
}
