# Crypto and Security Validation Integration Audit

**Status:** Integration candidate; not approved for merge  
**Integration branch:** `integration/crypto-security-validation`  
**Starting point:** PR #51 head `927e4f2cb2f8885faccb847c82eac16135f43bd4`  
**Selected Crypto chain:** #28 → #35 → #51  
**Security Validation chain:** #28 → #26 → #27 → #39

## 1. Purpose and merge boundary

This branch combines the selected Crypto implementation with the compatible Security Validation tests, fuzz harness, workflows, and review evidence. It is intentionally based on PR #51, not on PR #39.

The two original branches diverged after PR #28. GitHub Compare reports the PR #51 head and PR #39 head as diverged, with merge base `3ab35c3acf00d0dbd4df7e14ec0fc199e904a2a9` (the selected PR #28 head), 81 commits ahead and 30 behind in the requested comparison direction. A direct merge of PR #39 into PR #51 would therefore carry substantial unrelated ancestry and could silently replace newer Crypto changes.

## 2. Source-of-truth decisions

### Retained from the selected Crypto chain (#51)

- Production `argon2id.rs` and `hkdf_sha256.rs` from the #51 head.
- The #51 `ark-crypto/Cargo.toml`, including Argon2's upstream `zeroize` feature and the calibration benchmark target.
- The #51 KDF module exports, including `MAX_HKDF_SALT_LEN`.
- KDF contract documents, calibration harness/workflow, and current Crypto hardening.
- The #51 branch's existing dependency lockfile.

### Ported from Security Validation (#39)

- Standalone `fuzz/` package and both API-connected fuzz targets.
- Bounded KDF fuzz-smoke workflow and 30-minute-per-target sustained-fuzz workflow.
- Public API integration tests and adversarial negative tests.
- A-03, A-06, A-07 and Ali reconciliation reports, plus the KDF threat model.
- Fuzz harness documentation and evidence references.

### Deliberately not copied from #39

The #39 branch contains older snapshots of `argon2id.rs`, `hkdf_sha256.rs`, `kat_tests.rs`, `kdf/mod.rs`, and `ark-crypto/Cargo.toml`. Those snapshots predate the #51 hardening. They were not copied over the selected Crypto implementation.

Instead, the RFC 9106 structural-bound regression was ported into the #51 KAT suite. The #51 HKDF salt-bound regression remains intact. This avoids reverting F-28-01/F-28-02/F-28-04 work or removing the public salt bound.

## 3. What the integration tests now cover

- Public Argon2id and HKDF API integration tests.
- Adversarial negative inputs and fail-closed validation.
- Secret-safe error formatting and redaction checks.
- Registered HKDF purpose separation.
- RFC 9106 structural constraint `m >= 8 * p` on the test-only KAT path.
- Fuzz targets invoking the actual public `ark-crypto` APIs rather than a local reimplementation.
- Bounded CI smoke execution for both Argon2id and HKDF.

The sustained fuzz campaign previously recorded by Security Validation ran on commit `1b935a7226ec96d2a6e28f834d8e5d01af0edc94`, not on this integration head. Its 30-minute-per-target result is retained as historical evidence only. It is not represented as a sustained run against the integrated #51 code. The PR smoke workflow must pass on this branch; a fresh sustained campaign should be run after the workflow is available from the default branch.

## 4. Security limitations that remain explicit

- F-28-02 is only partially mitigated: Argon2's upstream zeroize feature is enabled, but complete wiping of Argon2 internal memory and HKDF/HMAC/SHA-256 temporaries is not guaranteed by the current dependency feature set.
- KDF input-length validation does not establish IKM entropy or provenance. The future credential/key-lifecycle owner must enforce approved key origin.
- OS CSPRNG salt generation and persisted salt lifecycle are not implemented in the current workspace.
- Calibration evidence measures configured Argon2 memory cost, not process peak RSS; representative constrained-hardware and concurrent-pressure evidence remain open.
- No AEAD, nonce lifecycle, key wrapping, storage, recovery, credential lifecycle, or service implementation is claimed.
- Sustained fuzzing and smoke tests are robustness evidence for exercised inputs, not cryptographic proof or a guarantee of absence of vulnerabilities.

## 5. Validation and review gates

The following must be checked on the exact final integration head:

- [ ] All standard repository CI checks pass.
- [ ] KDF fuzz-smoke workflow passes for both targets.
- [ ] Rust formatting, tests, Clippy, and MSRV checks pass.
- [ ] No selected Crypto production source was regressed by the Security Validation port.
- [ ] Review threads and any findings are resolved or explicitly dispositioned.
- [ ] Crypto owner reviews the final KDF API, dependency, and contract state.
- [ ] Independent Security Validation reviewer reviews the exact integration head.
- [ ] Required human approvals are present before merge.

The previous sustained fuzz run #45792917582 is evidence for its recorded commit only. PR #28, #26, #27, #35, #39, and #51 review records are not converted into approval of this new integration head. Prior `COMMENT` reviews remain comments, not approvals.

## 6. Merge policy

This branch is an integration candidate for review. It does not authorize merging PR #28, #35, #51, #26, #27, or #39, and it does not claim that either chain has been merged into `main`.

Do not merge the original stacked PRs independently after this integration without reconciling the selected ancestry and the final integration result. No branch history is rewritten by this audit.
