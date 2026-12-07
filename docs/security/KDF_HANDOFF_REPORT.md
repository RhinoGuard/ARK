# KDF Contract-Gate Handoff Report

**Repository:** [RhinoGuard/ARK](https://github.com/RhinoGuard/ARK)<br>
**S-06:** [Issue #29](https://github.com/RhinoGuard/ARK/issues/29) — closed as completed before this handoff.<br>
**S-07:** [Issue #37](https://github.com/RhinoGuard/ARK/issues/37) — closed as completed (2026-12-03).<br>
**S-08:** [Issue #40](https://github.com/RhinoGuard/ARK/issues/40) — closed as completed (2026-12-03); A-08 issues #41–#50 are also closed.<br>
**Selected Crypto candidate:** [PR #28](https://github.com/RhinoGuard/ARK/pull/28), open, based on `main`.<br>
**Contract-gate branch:** [PR #35](https://github.com/RhinoGuard/ARK/pull/35), open, based on PR #28's branch.<br>
**S-08 hardening branch:** [PR #51](https://github.com/RhinoGuard/ARK/pull/51), Draft, based on PR #35's branch.

## Sunday KDF handoff

Current PR #51 head: `adf07bde8f8a954fe91537af3bb5b471292cae64` (open, Draft). Saturday cleanup is pushed on this head. The independent review on prior head `fde16bd264` is `COMMENT`, not approval. Findings F-28-01, F-28-02, and F-28-04 are implemented and covered by the previously recorded CI run; review remains a comment, and Issue #38 remains open pending PR merge.

Calibration evidence on prior head `fde16bd264f532d191010afc2aadd5858433fba0`: CI [#47076725616](https://github.com/RhinoGuard/ARK/actions/runs/47076725616); cross-platform calibration [#47076701738](https://github.com/RhinoGuard/ARK/actions/runs/47076701738), artifacts for Windows, Ubuntu, and macOS linked below. The calibration reports configured Argon2 memory-block cost, not process peak RSS. No peak-RSS, concurrent-pressure, or constrained-hardware measurement is claimed.

## Executive summary

S-06's KDF contract work and PR #3/#28 reconciliation are recorded on PR #35; Issue #29 is already closed. S-07's outstanding cross-platform calibration workflow has now completed successfully and retained raw output and runner metadata. S-08's Crypto-owned findings are implemented in PR #51, whose exact current head passed formatting, builds, Clippy, tests, MSRV checks, dependency audit, commit validation, and cross-platform calibration.

PR #51 remains open and Draft. Independent Security Validation submitted review [#6177307842](https://github.com/RhinoGuard/ARK/pull/51#pullrequestreview-6177307842) with state `COMMENT` on head `fde16bd264`; this is a review comment, not an approval. Issues #41–#50 were closed as completed. Issue #38 remains open pending PR #51 merge. No PR was merged and no branch history was rewritten.

## S-08 changes and review findings

PR #51 changes:

| Finding | Change | Evidence and limitation |
|---|---|---|
| F-28-01 | Removed `PartialEq`/`Eq` from secret-bearing `HkdfIkm`. | Compile-fail doctest rejects equality on the wrapper. |
| F-28-02 | Enabled Argon2 0.5's upstream `zeroize` feature. | The pinned `hkdf` 0.12.4, `hmac` 0.12.1, and `sha2` 0.10.9 have no `zeroize` feature. Argon2's full memory-block array and HKDF/HMAC temporaries are not guaranteed wiped. Returned outputs are zeroizing; this is not complete process-memory erasure. |
| F-28-04 | Bounded optional HKDF salt to 64 bytes and added a fieldless error. | Regression test covers 64-byte, 65-byte, and empty salts. |

The HKDF contract explicitly states that a 16-byte minimum checks length only; it does not prove entropy or provenance. The Crypto owner accepted the six existing ARK/v1 purpose labels, semantics, and compatibility rules in PR #51. Independent review comment #6177307842 was submitted with state `COMMENT`; it is not an approval.

## CCB disposition

| Gate | Disposition | Remaining boundary |
|---|---|---|
| CCB-01 / CCB-06 — IKM provenance | Contract and regression coverage delivered. | Future credential/key-lifecycle owner must enforce approved provenance; current KDF receives caller bytes. |
| CCB-02 — six purposes | Crypto owner accepts the six exact labels, semantics, and compatibility rules; regression tests lock the labels. | Independent review comment #6177307842 (`COMMENT`), not approval. |
| CCB-03 — salt/CSPRNG ownership | Crypto confirms the KDF validates and derives; the future credential-lifecycle owner obtains OS-CSPRNG bytes, persists the salt, and reuses it on unlock. | No credential-lifecycle service or RNG implementation exists in this workspace. |
| CCB-04 — Argon2 calibration | Six-profile harness passed on Ubuntu, Windows, and macOS. Raw outputs and runner metadata are retained. | Peak-RSS, concurrency pressure, and representative constrained-hardware evidence remain outstanding. |
| CCB-05 — service errors | Explicitly deferred; the workspace has no service/auth/session/broker boundary. | Implement sanitized mapping when that service exists. |
| CCB-07 — persisted metadata | Explicitly deferred; the workspace has no credential-persistence or storage subsystem. | Storage owner must define authenticated metadata, versioning, migration, and rollback behavior. |

Follow-up Issues #31–#34 are currently closed with reason `not_planned`. They need maintainer-approved reopening or replacement before the remaining lifecycle, service, persistence, and resource-measurement work is actively tracked. No issue status was changed.

## Validation and calibration evidence

- Current PR #51 head `927e4f2cb2f8885faccb847c82eac16135f43bd4` passed GitHub Actions [ARK CI run #47664424889](https://github.com/RhinoGuard/ARK/actions/runs/47664424889) (`success`). This is the exact current-head CI evidence.
- Prior PR #51 head `fde16bd264f532d191010afc2aadd5858433fba0` passed all six CI jobs in [run #47076725616](https://github.com/RhinoGuard/ARK/actions/runs/47076725616): Windows, Ubuntu, macOS, Rust 1.85 MSRV, locked dependency audit, and commit-message validation. Formatting, workspace build, Clippy, and tests passed in all OS jobs and MSRV.
- The same exact head passed [Argon2id calibration run #47076701738](https://github.com/RhinoGuard/ARK/actions/runs/47076701738) on Windows, Ubuntu, and macOS. Command: `cargo bench -p ark-crypto --bench argon2id_calibration`. Each of six profiles used three warm-ups and fifteen timed samples. Raw output and runner metadata: [Windows](https://api.github.com/repos/RhinoGuard/ARK/actions/artifacts/15704895456/zip), [Ubuntu](https://api.github.com/repos/RhinoGuard/ARK/actions/artifacts/15703273447/zip), [macOS](https://api.github.com/repos/RhinoGuard/ARK/actions/artifacts/15703183705/zip).
- Calibration results are historical and apply to `fde16bd264...`; no calibration run is recorded for `927e4f2...`.
- The harness reports configured Argon2 memory-block cost, not process peak RSS. Hosted runner labels do not establish stable CPU/RAM profiles. No constrained-device or concurrent KDF memory-pressure run was performed.
- Local Cargo tests could not access crates.io from this environment. The exact-head CI run above completed successfully.

## PR and handoff status

- PR #28 remains the selected hardened candidate.
- PR #35 remains the contract/calibration continuation stacked on PR #28. Its current head passed all six CI jobs in [run #45646070514](https://github.com/RhinoGuard/ARK/actions/runs/45646070514).
- PR #51 remains open and Draft, based on PR #35's branch. Independent Security Validation review #6177307842 is `COMMENT`, not `APPROVE`; Issue #38 remains open pending merge.
- Current PR #51 head is `927e4f2cb2f8885faccb847c82eac16135f43bd4`; exact-head CI run #47664424889 succeeded. The latest calibration evidence remains on prior head `fde16bd264f532d191010afc2aadd5858433fba0`.
- PR #3 remains divergent from PR #28 and is not proposed as a separate merge path. Neither branch was rewritten.
- PRs #26 and #27 retain their staged ancestry; this work did not edit or merge them.
- No AEAD, key wrapping, nonce lifecycle, storage, credential lifecycle, recovery, or service implementation is claimed.

S-07 (#37) and S-08 (#40) are closed as completed. Issue #38 remains open pending PR #51 merge. No merge or Foundation-exit approval is claimed.
