# ADR 0004: Input TCPC Selection for the 28 V PD Input

## Context

`tps-husb` targets a USB-C input that can negotiate up to 28 V. 28 V is a PD 3.1 Extended Power Range (EPR) fixed PDO — EPR also defines 36 V and 48 V — while PD 3.0 stops at 20 V / 5 A (100 W).

The hub's PD policy runs in the MCU: the ESP32-S3 is the TCPM and constructs every PD message. The board therefore needs only a TCPC PHY — CC logic, BMC encode/decode, message buffering — not a chip that owns negotiation.

The previous variant's input PHY, onsemi FUSB302B, cannot serve this design point on two counts: its recommended VBUS operating maximum is 21 V, and its `SWITCHES1` SPECREV field only encodes PD revisions 1.0 and 2.0, so it cannot even signal a revision 3.x message.

Hynetek's own material documents HUSB311 as PD 3.1-capable, and is internally inconsistent about it:

- Application articles, published on Hynetek's own site from 2021 through 2023, state that HUSB311 "符合最新的 USB Type-C 和 PD3.1 标准", "支持 140W（28V/5A）供电和取电", publish a 140 W PD3.1 **sink** evaluation board built on HUSB311, and list `EPR28V` plus AVS `15V~28V` in its reference design. Sources: <https://www.hynetek.com/2563.html> (2021-11-19), <https://www.hynetek.com/2589.html> (2022-04-02), <https://www.hynetek.com/2596.html> (2022-06-03), <https://en.hynetek.com/2621.html> (2023-01-03), and Hynetek's own CSDN account. Wayback snapshots from 2022 confirm these pages are not retro-edited: `web.archive.org/web/20221003013042/https://en.hynetek.com/2589.html`.
- The product page, the PD-DRP selection table, the `EVB_HUSB311_BLA` user manual (RD-2206, "allow up to 100W of power delivery"), and both datasheet revisions (Rev 2.6, Rev 2.10) instead claim PD 3.0 and up to 100 W; the selection table marks only HUSB311C as PD 3.1. The datasheet publishes no VBUS functional operating range; its 30 V VBUS figure is an absolute maximum that it describes as a stress rating.

## Decision

Use Hynetek HUSB311BLA (QFN-14L, 2.5 × 2.5 mm, 7-bit address `0x4E`) as the input TCPC PHY, with the ESP32-S3 implementing PD 3.1 EPR negotiation on top of it.

Two independent grounds support this. First, EPR is a TCPM concern: the PHY transports messages that the TCPM constructs, and HUSB311's message layer already carries what EPR needs — `MESSAGE_HEADER_INFO.USBPD_SPECREV` encodes `10b` = Revision 3.0 and `RECEIVE_DETECT` accepts SOP, SOP', SOP'', `SOP_DBG'` and `SOP_DBG''` frames. Second, the vendor's own application documentation states PD 3.1 support with 140 W (28 V / 5 A) sourcing and sinking, and the reference design exercises EPR 28 V. Its 30 V VBUS absolute maximum is above a 28 V rail, but the datasheet publishes no functional VBUS range, so 28 V operation stays a validation item.

Both halves of that decision are now in place on the board: the port driver is the upstream
[`husb311`](https://crates.io/crates/husb311) crate (`0.1.0`, sync and async), and the
firmware's TCPM negotiates PD fixed and PPS against the upstream source. EPR itself is not
implemented, so 28 V remains a target rather than a capability.

## Consequences

- The decision rests on Hynetek's application documentation; the same vendor's datasheet and selection table claim PD 3.0 / 100 W. That conflict is a known risk, not a resolved fact: bring-up must validate 28 V VBUS operation and EPR negotiation, and the result must be recorded against this ADR.
- The firmware must implement the rest of the EPR path — cable e-marker discovery, EPR mode entry, EPR source capabilities, keepalive, and exit — before 28 V operation can be claimed. Fixed and PPS negotiation do not exercise any of it.
- The `VBUS` pin (2) is wired straight to `PDIN` with nothing in between, so the pin carries the full upstream rail: the 30 V absolute maximum is the only limit standing between a 28 V contract and the part.
- Protection coordination must be verified: the input TVS is SMBJ28A, whose minimum breakdown (31.1 V) already sits above the part's 30 V VBUS absolute maximum and whose rated clamp is higher still, so the TVS alone cannot hold the pin below its limit.
- If validation fails, the fallbacks are PD 3.1-claimed parts. Hynetek's PD 3.1 TCPC (HUSB311C) is offered in WLCSP-9B only, so that path implies a board change.

## Alternatives considered

- **Keep FUSB302B** (`tps-fusb`): rejected — 21 V functional VBUS limit and no way to signal a PD revision above 2.0.
- **HUSB311C**: marked PD 3.1 in Hynetek's selection table, but available only as WLCSP-9B so it is not footprint-compatible, and its own datasheet (Rev 1.4) still reads "Supported PD 3.0 except Fast Role Swap Function and Chunked Message" with a 100 W cap — the same vendor-level inconsistency as HUSB311.
- **HUSB238A / HUSB239 / HUSB251**: EPR-capable, but they are sink controllers with built-in policy. Adopting one moves negotiation out of the MCU and rewrites the firmware architecture; none is compatible with the current footprint.
- **WCH CH224Q** (the `tps-sw` input part): vendor-claims PD3.2 EPR and a 28 V request level, so it needs no custom EPR work. Rejected because it is an autonomous sink controller — it owns negotiation and exposes only status and level registers, not a TCPM/PD-message interface — which abandons the MCU-as-TCPM architecture this variant is built on, and it is a different package and pinout.
