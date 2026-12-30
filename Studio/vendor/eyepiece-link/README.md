# Eyepiece USB library

Source: [PC Display v0.8.0, eyepiece-link 0.5.0](https://github.com/tinkerglass-org/tinkerglass-mod-pcdisplay/tree/v0.8.0/host/crates/eyepiece-link) and its two protocol definitions from host/contract. Licensed under AGPL-3.0-or-later. See LICENSE, NOTICE and THIRD-PARTY-NOTICES.

FPV Studio changes, 2026-12-30

- Made the Cargo manifest and build script independent of the upstream workspace.
- Added bounded frame timestamps in src/link.rs and src/stats.rs so SimView can validate individual receipts.
- Normalized trailing whitespace in THIRD-PARTY-NOTICES.

Only the USB library is linked into the Windows application.
