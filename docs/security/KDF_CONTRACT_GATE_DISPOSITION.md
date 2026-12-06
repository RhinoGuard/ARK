# KDF Contract-Gate Disposition and PR Reconciliation

- Umbrella work: S-07 / Issue #37; prior coordination: Issues #5, #6, #29.
- Delivery PR: [#35](https://github.com/RhinoGuard/ARK/pull/35).
- Branch: `feat/crypto-kdf-contract-gates`, based on PR #28 head `3ab35c3acf00d0dbd4df7e14ec0fc199e904a2a9`.
- PR #35's latest head is listed in live PR metadata; GitHub Actions run [#45646070514](https://github.com/RhinoGuard/ARK/actions/runs/45646070514) passed all six checks on that head.
- Current PR #35 state: open, Ready for Review, base `fix/crypto-kdf-production-api-boundary`; not merged.
- This record is an implementation/evidence disposition, not independent security approval or merge authorization.

## S-08 security finding follow-up (Issue #40)

The focused follow-up branch is based on the live PR #35 branch. It addresses three findings from Issue #38:

| Finding | Change | Evidence | Remaining condition |
|---|---|---|---|
| F-28-01 | Removed `PartialEq`/`Eq` from `HkdfIkm`. | Compile-fail doctest rejects equality on the wrapper; PR #51 CI run passed. | Independent review on PR #51. |
| F-28-02 | Enabled Argon2 0.5's upstream `zeroize` feature. Pinned HKDF/HMAC/SHA-256 dependencies expose no `zeroize` feature; docs record that Argon2's full memory-block array and HKDF/HMAC temporaries are not guaranteed wiped. | `crates/ark-crypto/Cargo.toml`; upstream manifests and implementation; PR #51 CI run passed. | Independent review; residual memory-clearing limitation remains explicit. |
| F-28-04 | Added a 64-byte maximum for optional HKDF salt and a fieldless error. | Public API boundary test covers 64 bytes, 65 bytes, and empty salt; PR #51 CI run passed. | Independent review on PR #51. |

No equality operation, dependency guarantee, or full-memory zeroization claim is inferred beyond this evidence.

## 1. CCB disposition

| Gate | Disposition in this branch | Evidence | Remaining condition |
|---|---|---|---|
| CCB-01 / CCB-06 — IKM trust and provenance | Contract clarified; regression test demonstrates length validation is not entropy validation. | `HKDF_DOMAIN_SEPARATION_CONTRACT.md`; `hkdf_ikm_length_validation_does_not_claim_entropy`. | Caller provenance must be enforced by future credential/key-lifecycle owner; independent review. |
| CCB-02 — Six HKDF purposes | Crypto owner accepts all six canonical labels, semantics, and compatibility rules; test locks all six byte labels and checks distinct derivations. | `HKDF_DOMAIN_SEPARATION_CONTRACT.md`; `hkdf_registered_purpose_registry_is_stable`; S-08 follow-up PR decision record. | Independent review remains. |
| CCB-03 — CSPRNG, salt, key generation | Ownership boundary clarified: `ark-crypto` validates/derives only; future credential lifecycle obtains OS CSPRNG bytes, persists salt, and reuses stored salt on unlock. API docs corrected to say the KDF does not generate randomness. | `ARGON2ID_SECURITY_CONTRACT.md`; updated `derive_kek` docs; Crypto-owner E-03 comment on Issue #17 confirms the boundary. | No credential-lifecycle service exists, so no OS RNG integration is implemented. Tracked by [Issue #31](https://github.com/RhinoGuard/ARK/issues/31). |
| CCB-04 — Argon2 calibration | Six-profile harness passed on Ubuntu, Windows, and macOS with 3 warm-ups and 15 samples per profile. Raw outputs and runner metadata are retained. | Calibration run [#47072971219](https://github.com/RhinoGuard/ARK/actions/runs/47072971219); artifact links are in PR #51. | Peak-RSS, concurrency pressure, and representative constrained-hardware evidence remain outstanding. Follow-up #34 is currently closed as `not_planned`; it must be reopened or replaced before those items can be tracked there. |
| CCB-05 — Service-level sanitized errors | Explicitly deferred; current workspace has no service/auth/session/broker boundary. Existing KDF errors are fieldless and static. | `ARGON2ID_SECURITY_CONTRACT.md`; `HKDF_DOMAIN_SEPARATION_CONTRACT.md`. | Implement mapping when service exists; [Issue #32](https://github.com/RhinoGuard/ARK/issues/32). |
| CCB-07 — Persisted KDF metadata and migration | Explicitly deferred; no storage or credential-record subsystem exists. No speculative persistence format added. | `ARGON2ID_SECURITY_CONTRACT.md`. | Storage owner must define authenticated metadata, versioning, migration, and rollback behavior; [Issue #33](https://github.com/RhinoGuard/ARK/issues/33). |

## 2. Architecture boundary decisions

The current workspace has only `ark-core` and `ark-crypto`. The accepted architecture keeps `ark-core` free of concrete OS/crypto implementations and keeps `ark-crypto` focused on deterministic cryptographic primitives. The repository has no implemented `ark-storage`, `ark-session`, `ark-broker`, workspace credential service, or authentication service.

Accordingly:

- Do not add OS entropy generation to `ark-core`.
- Do not add a random source to `ark-crypto` without a reviewed architecture/API change and a real lifecycle owner.
- Generate a fresh 32-byte salt at creation/re-key time using the approved OS CSPRNG abstraction in the future credential lifecycle component.
- Persist the exact salt and parameters with the wrapper. Unlock loads that same salt; it never regenerates it.
- Fail closed if OS entropy acquisition fails; no deterministic/time/PID/zero-filled fallback.
- The KDF validates shape and derives. It cannot prove caller provenance, enforce service rate limits, or authenticate persisted metadata.

## 3. PR #3 versus PR #28 reconciliation

The repository compare endpoint reports the branches as diverged from merge base `bafa677d6b42e7b04b736fcc386cd8e4ea4d9943`: comparing PR #3 head `d705efd042ca31113eab3b2bdf63fb643fd27f8b` to PR #28 head `3ab35c3acf00d0dbd4df7e14ec0fc199e904a2a9` reports 16 commits ahead and 4 behind in that direction.

Disposition:

1. PR #28 remains the selected hardened Crypto integration candidate, as directed by Issue #29.
2. PR #3 must not be merged independently, rebased, force-pushed, or rewritten.
3. PR #35 is stacked directly on PR #28's exact head and does not merge PR #3 history.
4. The PR #3 Argon2id/HKDF contract documentation is restored in updated form; the old single-machine benchmark claim is not presented as fresh multi-platform evidence.
5. The missing IKM provenance regression and all-six-purpose registry regression are added directly to the current PR #28-based source tree.
6. Any further PR #3-only behavior must be ported only if a concrete acceptance requirement is demonstrated to be absent from PR #28 and reviewed in this stacked PR.

This preserves the staged ancestry and avoids creating a second independent Crypto merge path.

## 4. Validation status — refreshed for S-07

- PR #35 targets PR #28's selected Crypto branch and is 25 commits ahead / 0 behind at its current live head.
- GitHub Actions run [#45646070514](https://github.com/RhinoGuard/ARK/actions/runs/45646070514) passed all six jobs on PR #35's current head: Windows, macOS, Ubuntu, Rust 1.85 MSRV, locked dependency audit, and commit validation.
- Current PR #51 head `927e4f2cb2f8885faccb847c82eac16135f43bd4` passed the six-job matrix in run [#47664424889](https://github.com/RhinoGuard/ARK/actions/runs/47664424889). The cross-platform calibration run remains historical evidence from an earlier PR #51 head; it is not a calibration of the current head.
- Argon2 calibration run [#47072971219](https://github.com/RhinoGuard/ARK/actions/runs/47072971219) passed on Ubuntu, Windows, and macOS. It ran six profiles with three warm-ups and fifteen timed samples per profile; raw outputs and runner metadata are retained as run artifacts linked from PR #51.
- The harness reports configured Argon2 memory cost, not process peak RSS. Hosted runners do not represent constrained hardware, and no concurrent KDF memory-pressure test was run.
- Local Cargo tests could not reach crates.io in this environment; the GitHub CI matrix passed formatting, builds, Clippy, and tests on all three OS jobs and MSRV.
- Independent Security Validation remains mandatory. PR #35 has a `COMMENT` review. PR #51 also has a `COMMENT` review on an earlier head; neither is an approval of the current integration head.

## 5. Explicit non-claims

This branch does not implement or claim OS CSPRNG salt generation, credential persistence, authentication throttling, global KDF admission control, service-level error mapping, authenticated metadata, AEAD, nonce lifecycle, key wrapping, storage, recovery, peak-RSS evidence, constrained-hardware suitability, concurrent memory-pressure measurements, or an independent security audit.

## 6. Human review required

- [x] Crypto owner explicitly confirms the CCB-02 six-purpose registry semantics and compatibility contract (contract and S-08 follow-up PR).
- [x] Crypto owner confirms the CCB-03 salt-generation ownership split in the E-03 comment on Issue #17.
- [ ] Independent reviewer approves the KDF API/docs/tests and RNG ownership boundary.
- [x] CI passes on PR #35's latest head (Run #45646070514, 6/6).
- [x] Cross-platform benchmark workflow completed and artifacts were retained on an earlier PR #51 head (Run #47072971219); the evidence is historical and does not replace a current-head calibration.
- [ ] Process peak-memory and representative constrained-hardware/concurrency evidence are collected or explicitly dispositioned.
- [ ] Follow-ups #31–#34 remain linked; all four are currently closed as `not_planned`, so reopen or replacement authorization is needed to track remaining work.
