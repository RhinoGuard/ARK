# KDF Contract-Gate Handoff Report

**Repository:** [RhinoGuard/ARK](https://github.com/RhinoGuard/ARK)<br>
**S-06:** [Issue #29](https://github.com/RhinoGuard/ARK/issues/29) — closed as completed before this handoff.<br>
**S-07:** [Issue #37](https://github.com/RhinoGuard/ARK/issues/37) — remains open.<br>
**S-08:** [Issue #40](https://github.com/RhinoGuard/ARK/issues/40) — remains open.<br>
**Selected Crypto candidate:** [PR #28](https://github.com/RhinoGuard/ARK/pull/28), open, based on `main`.<br>
**Contract-gate branch:** [PR #35](https://github.com/RhinoGuard/ARK/pull/35), open, based on PR #28's branch.<br>
**S-08 hardening branch:** [PR #51](https://github.com/RhinoGuard/ARK/pull/51), Draft, based on PR #35's branch.

## Executive summary

S-06's KDF contract work and PR #3/#28 reconciliation are recorded on PR #35; Issue #29 is already closed. S-07's outstanding cross-platform calibration workflow has now completed successfully and retained raw output and runner metadata. S-08's Crypto-owned findings are implemented in PR #51, whose exact current head passed formatting, builds, Clippy, tests, MSRV checks, dependency audit, commit validation, and cross-platform calibration.

PR #51 is intentionally still Draft. Independent Security Validation review was requested from `alieliteworks-debug` and has not yet been submitted. No PR was merged and no branch history was rewritten.

## S-08 changes and review findings

PR #51 changes:

| Finding | Change | Evidence and limitation |
|---|---|---|
| F-28-01 | Removed `PartialEq`/`Eq` from secret-bearing `HkdfIkm`. | Compile-fail doctest rejects equality on the wrapper. |
| F-28-02 | Enabled Argon2 0.5's upstream `zeroize` feature. | The pinned `hkdf` 0.12.4, `hmac` 0.12.1, and `sha2` 0.10.9 have no `zeroize` feature. Argon2's full memory-block array and HKDF/HMAC temporaries are not guaranteed wiped. Returned outputs are zeroizing; this is not complete process-memory erasure. |
| F-28-04 | Bounded optional HKDF salt to 64 bytes and added a fieldless error. | Regression test covers 64-byte, 65-byte, and empty salts. |

The HKDF contract explicitly states that a 16-byte minimum checks length only; it does not prove entropy or provenance. The Crypto owner accepted the six existing ARK/v1 purpose labels, semantics, and compatibility rules in PR #51. Independent review remains separate.

## CCB disposition

| Gate | Disposition | Remaining boundary |
|---|---|---|
| CCB-01 / CCB-06 — IKM provenance | Contract and regression coverage delivered. | Future credential/key-lifecycle owner must enforce approved provenance; current KDF receives caller bytes. |
| CCB-02 — six purposes | Crypto owner accepts the six exact labels, semantics, and compatibility rules; regression tests lock the labels. | Independent review remains pending. |
| CCB-03 — salt/CSPRNG ownership | Crypto confirms the KDF validates and derives; the future credential-lifecycle owner obtains OS-CSPRNG bytes, persists the salt, and reuses it on unlock. | No credential-lifecycle service or RNG implementation exists in this workspace. |
| CCB-04 — Argon2 calibration | Six-profile harness passed on Ubuntu, Windows, and macOS. Raw outputs and runner metadata are retained. | Peak-RSS, concurrency pressure, and representative constrained-hardware evidence remain outstanding. |
| CCB-05 — service errors | Explicitly deferred; the workspace has no service/auth/session/broker boundary. | Implement sanitized mapping when that service exists. |
| CCB-07 — persisted metadata | Explicitly deferred; the workspace has no credential-persistence or storage subsystem. | Storage owner must define authenticated metadata, versioning, migration, and rollback behavior. |

Follow-up Issues #31–#34 are currently closed with reason `not_planned`. They need maintainer-approved reopening or replacement before the remaining lifecycle, service, persistence, and resource-measurement work is actively tracked. No issue status was changed.

## Validation and calibration evidence

- The PR #51 implementation commit passed all six checks in [ARK CI run #47073054838](https://github.com/RhinoGuard/ARK/actions/runs/47073054838): Windows, Ubuntu, macOS, Rust 1.85 MSRV, locked dependency audit, and commit-message validation. Formatting, workspace build, Clippy, and tests passed in all OS jobs and MSRV.
- The same implementation commit passed [Argon2id calibration run #47072971219](https://github.com/RhinoGuard/ARK/actions/runs/47072971219) on Windows, Ubuntu, and macOS. Command: `cargo bench -p ark-crypto --bench argon2id_calibration`. Each of six profiles used three warm-ups and fifteen timed samples.
- A later handoff-only documentation commit refreshes the report. CI and calibration status for the current PR head, plus its exact SHA, are recorded in the live PR description.
- Raw output and runner metadata are retained as artifacts:
- [Windows artifact](https://api.github.com/repos/RhinoGuard/ARK/actions/artifacts/15702561445/zip)
  - [Ubuntu artifact](https://api.github.com/repos/RhinoGuard/ARK/actions/artifacts/15703280158/zip)
  - [macOS artifact](https://api.github.com/repos/RhinoGuard/ARK/actions/artifacts/15701459287/zip)
- The harness reports configured Argon2 memory-block cost, not process peak RSS. Hosted runner labels do not establish stable CPU/RAM profiles. No constrained-device or concurrent KDF memory-pressure run was performed.
- Local Cargo tests could not access crates.io from this environment. CI above ran and passed the tests on all three platforms and MSRV.

## PR and handoff status

- PR #28 remains the selected hardened candidate.
- PR #35 remains the contract/calibration continuation stacked on PR #28. Its current head passed all six CI jobs in [run #45646070514](https://github.com/RhinoGuard/ARK/actions/runs/45646070514).
- PR #51 is Draft, based on PR #35's branch. Its exact head and evidence are recorded above and in the PR body. Independent Security Validation review is requested but not yet submitted.
- PR #3 remains divergent from PR #28 and is not proposed as a separate merge path. Neither branch was rewritten.
- PRs #26 and #27 retain their staged ancestry; this work did not edit or merge them.
- No AEAD, key wrapping, nonce lifecycle, storage, credential lifecycle, recovery, or service implementation is claimed.

S-07 and S-08 remain open until the approved follow-ups and independent review gates are handled by their owners. No merge, issue closure, or Foundation-exit approval is claimed.
