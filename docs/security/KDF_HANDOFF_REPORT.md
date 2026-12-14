# KDF Contract-Gate Handoff Report

**Repository:** [RhinoGuard/ARK](https://github.com/RhinoGuard/ARK)<br>
**S-06:** [Issue #29](https://github.com/RhinoGuard/ARK/issues/29) — closed as completed before this handoff.<br>
**S-07:** [Issue #37](https://github.com/RhinoGuard/ARK/issues/37) — closed as completed (2026-12-03).<br>
**S-08:** [Issue #40](https://github.com/RhinoGuard/ARK/issues/40) — closed as completed (2026-12-03); A-08 issues #41–#50 are also closed.<br>
**Selected Crypto candidate:** [PR #28](https://github.com/RhinoGuard/ARK/pull/28), open, based on `main`.<br>
**Contract-gate branch:** [PR #35](https://github.com/RhinoGuard/ARK/pull/35), open, based on PR #28's branch.<br>
**S-08 hardening branch:** [PR #51](https://github.com/RhinoGuard/ARK/pull/51), Draft, based on PR #35's branch.

## Sunday KDF handoff

Current PR #51 head: `927e4f2cb2f8885faccb847c82eac16135f43bd4` (open, Draft), based on PR #35 head `4e2891b5358a78bfb8e17ac9f2f9a87244e567ce`. This exact head passed the six-job ARK CI run #47664424889. The independent review remains `COMMENT` on an earlier head, not approval of this SHA. Findings F-28-01, F-28-02, and F-28-04 are implemented with the limitations below; Issue #38 remains open pending integration and merge review.

Calibration evidence exists on prior PR #51 head `fde16bd264f532d191010afc2aadd5858433fba0`: CI run #47076725616 and cross-platform calibration run #47076701738 (Windows, Ubuntu, macOS). The calibration reports configured Argon2 memory-block cost, not process peak RSS. No peak-RSS, concurrent-pressure, or constrained-hardware measurement is claimed. These runs do not validate current head `927e4f2`; fresh calibration remains an owner follow-up.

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

- Current PR #51 head `927e4f2cb2f8885faccb847c82eac16135f43bd4` passed all six jobs in [ARK CI run #47664424889](https://github.com/RhinoGuard/ARK/actions/runs/47664424889): Windows, Ubuntu, macOS, Rust 1.85 MSRV, locked dependency audit, and commit-message validation. The earlier calibration evidence remains on `fde16bd`; it is not current-head calibration.
- The same exact head passed [Argon2id calibration run #47076701738](https://github.com/RhinoGuard/ARK/actions/runs/47076701738) on Windows, Ubuntu, and macOS. Command: `cargo bench -p ark-crypto --bench argon2id_calibration`. Each of six profiles used three warm-ups and fifteen timed samples. Raw output and runner metadata: [Windows](https://api.github.com/repos/RhinoGuard/ARK/actions/artifacts/15704895456/zip), [Ubuntu](https://api.github.com/repos/RhinoGuard/ARK/actions/artifacts/15703273447/zip), [macOS](https://api.github.com/repos/RhinoGuard/ARK/actions/artifacts/15703183705/zip).
- These are historical exact-head results. The Saturday documentation/workflow cleanup commit has not yet received its own CI/calibration run.
- The harness reports configured Argon2 memory-block cost, not process peak RSS. Hosted runner labels do not establish stable CPU/RAM profiles. No constrained-device or concurrent KDF memory-pressure run was performed.
- Local Cargo tests could not access crates.io from this environment. CI above ran and passed the tests on all three platforms and MSRV.

## PR and handoff status

- PR #28 remains the selected hardened candidate.
- PR #35 remains the contract/calibration continuation stacked on PR #28. Its current head `4e2891b5358a78bfb8e17ac9f2f9a87244e567ce` passed all six CI jobs in [run #45646070514](https://github.com/RhinoGuard/ARK/actions/runs/45646070514).
- PR #51 remains open and Draft, based on PR #35's branch. Independent Security Validation review #6177307842 is `COMMENT`, not `APPROVE`, and is not approval of the current head. Issue #38 remains open pending merge.
- PR #3 remains divergent from PR #28 and is not proposed as a separate merge path. Neither branch was rewritten.
- PRs #26 and #27 retain their staged ancestry; this work did not edit or merge them.
- No AEAD, key wrapping, nonce lifecycle, storage, credential lifecycle, recovery, or service implementation is claimed.

S-07 (#37) and S-08 (#40) are closed as completed. Issue #38 remains open pending PR #51 merge. No merge or Foundation-exit approval is claimed.


## PR #58 Integration Handoff Addendum (2026-12-12)

The selected Crypto and Security Validation integration is tracked in [PR #58](https://github.com/RhinoGuard/ARK/pull/58), exact code head `02de1fa12fac039a54535d24b9f66b70f2c8cc2b`. This addendum records its evidence separately from the earlier PR #51 handoff above.

- **CI:** All 10 reported checks succeeded on `02de1fa1`; the Security Validation review records the individual cross-platform Rust, calibration, dependency-audit, fuzz-smoke, MSRV, and commit-message checks.
- **Sustained fuzzing:** Issue [#60](https://github.com/RhinoGuard/ARK/issues/60) is closed. Both Argon2id and HKDF targets ran for 1,806 seconds on the exact integration head with zero crashes; logs, toolchain, and artifact hashes are in [the evidence comment](https://github.com/RhinoGuard/ARK/issues/60#issuecomment-7493064250).
- **Cross-platform calibration:** [Workflow run #48882463259](https://github.com/RhinoGuard/ARK/actions/runs/48882463259) completed successfully on Ubuntu, Windows, and macOS. Exact-head results, 3 warm-ups, 15 samples per profile, runner details, raw output, and checksums are recorded in [Issue #61's evidence comment](https://github.com/RhinoGuard/ARK/issues/61#issuecomment-7636021903).
- **Measurement boundary:** The reported memory is configured Argon2 cost, not process peak RSS. Measurements are single-process and do not establish concurrent-load or constrained-device behavior.
- **Review and remaining state:** Security Validation and Crypto-owner approvals are recorded on PR #58. Issue #61 also tracks this handoff linkage. PR #58 remains Draft pending the final exact-head re-review after this documentation-only update and the separate governance gate; no merge or Foundation-exit approval is implied.


## Final repository state — 2026-12-13

This section supersedes earlier PR-state statements in the historical handoff above.

- Consolidated Crypto and Security Validation integration was merged through [PR #58](https://github.com/RhinoGuard/ARK/pull/58) into `main` at `e03367a9e0cbda94c76fa41dd88823d3a0f815a0`.
- PRs #28, #35, #26, #27, and #39 are closed without individual merges. Their file-level changes were consolidated in PR #58; do not merge the legacy branches independently.
- Post-merge [ARK CI run #49130633503](https://github.com/RhinoGuard/ARK/actions/runs/49130633503) succeeded for Ubuntu, Windows, macOS, MSRV 1.85, and locked dependency audit. Commit-message validation was skipped for the push event.
- Sustained fuzz and cross-platform calibration evidence remains tied to its recorded code head. The later commits before merge changed only `docs/reviews/CRYPTO_SECURITY_INTEGRATION_AUDIT.md` and this handoff report; KDF implementation, Cargo manifests/lockfile, and fuzz targets were unchanged.
- Configured Argon2 memory cost is not process peak RSS. Concurrent-load and constrained-device memory-pressure evidence remain unclaimed.
- This handoff closes the KDF integration handover only. It does not claim that storage, key wrapping, AEAD, nonce lifecycle, credential persistence, recovery, authorization, or runtime services are implemented.

**Current disposition:** KDF integration merged; main CI green; remaining limitations are explicitly retained for their owning future workstreams.
