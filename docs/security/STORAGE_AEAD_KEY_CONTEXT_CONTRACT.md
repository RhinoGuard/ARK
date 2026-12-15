# ARK Storage AEAD & Key-Context Cryptographic Contract (`[ST-06]`)

- **Status:** **PROPOSED FOR OWNER REVIEW** — Not binding until explicitly approved by Systems/Storage (`@ElmanCod110`) and Security Validation (`@alieliteworks-debug`).
- **Issue:** [ST-06 / Issue #76](https://github.com/RhinoGuard/ARK/issues/76) (Parent: [ST-00 / Issue #70](https://github.com/RhinoGuard/ARK/issues/70))
- **Accountable Owner:** Saleh (`@ZeroTrace79`) — Crypto Subsystem
- **Required Reviewers:** Elman (`@ElmanCod110`), Ali (`@alieliteworks-debug`)
- **Related Documents:** `docs/cryptography/CRYPTOGRAPHY.md`, `docs/decisions/ADR-0005-core-foundation.md`, `docs/decisions/ADR-0006-versioned-storage-envelope.md` (Proposed), `docs/security/HKDF_DOMAIN_SEPARATION_CONTRACT.md`, `docs/security/ARGON2ID_SECURITY_CONTRACT.md`
- **Relevant Invariants:** `ARK-SEC-013` through `ARK-SEC-020`, `ARK-SEC-027`, `ARK-SEC-028`, `ARK-SEC-030`, `ARK-SEC-031`

> **Scope Discipline & Non-Implementation Notice:**
> This document is a **reviewable cryptographic contract specification** for Storage Sprint 01 (`ST-06`). It intentionally introduces **no runtime implementation**, **no `Cargo.toml` dependency changes**, and **no unapproved persistent wire-format assumptions**. Implementation in `crates/ark-crypto` must not begin until this contract receives two qualified non-author approvals (`@ElmanCod110` and `@alieliteworks-debug`).

---

## 1. Upstream Rust Implementation Selection, Version & Features

### 1.1 Selected Crate, Exact Version, and Features

To satisfy ARK's accepted primitive family (`XChaCha20-Poly1305`) without home-grown cryptography or custom streaming constructions, `ark-crypto` proposes the following upstream RustCrypto crate:

| Crate | Exact Version Pin | Enabled Features | `default-features` | License |
| :--- | :--- | :--- | :---: | :--- |
| **`chacha20poly1305`** | `=0.10.1` (workspace MSRV 1.85 compatible) | `["alloc", "zeroize"]` | `false` | Apache-2.0 / MIT |

### 1.2 Selection Rationale

1. **Ecosystem Consistency & Auditability:** `chacha20poly1305` is maintained by the `RustCrypto` organization (the same upstream authority already vetted for `argon2`, `hkdf`, `sha2`, and `zeroize` in `ark-crypto`). It has undergone independent third-party security audits (NCC Group) and is widely deployed in production Rust systems.
2. **192-bit Extended Nonce (`XChaCha20Poly1305`):** XChaCha20-Poly1305 uses a 24-byte (192-bit) nonce, eliminating the small-nonce birthday bound of 96-bit ChaCha20-Poly1305 / AES-GCM and providing strong defense-in-depth alongside ARK's deterministic/reserved nonce policy (Section 6).
3. **Strict Feature Minimization (`default-features = false`):**
   - `alloc`: Enables allocating `encrypt`/`decrypt` convenience paths if needed alongside buffer-oriented `encrypt_in_place_detached` / `decrypt_in_place_detached` while keeping the crate `no_std`-friendly in its core logic.
   - `zeroize`: Enables `ZeroizeOnDrop` for internal cipher state and key schedules (`KeyInit` / `XChaCha20Poly1305`).
   - **Explicitly Excluded Features:** `rand_core` / `getrandom` (nonce generation and allocation are governed by an explicit durable reservation contract, not hidden ad-hoc RNG calls inside `seal`), `stream` (ARK uses explicit chunked records with canonical AAD rather than an implicit streaming cipher wrapper), `heapless`, and `reduced-round`.
4. **No `unsafe` Rust in `ark-crypto`:** `ark-crypto` continues to enforce `#![forbid(unsafe_code)]`, `unwrap_used = "deny"`, `expect_used = "deny"`, `panic = "deny"`, and `missing_docs = "deny"`.

---

## 2. Narrow & Safe `Seal` / `Open` API Design

`ark-crypto` exposes a narrow, fail-closed, strongly typed AEAD boundary for Storage. Storage callers never manipulate raw key bytes, raw cipher instances, or unstructured byte-slice AADs.

### 2.1 Proposed Public Types (Conceptual Contract — Not Yet Implemented)

```rust
/// 24-byte (192-bit) XChaCha20-Poly1305 nonce.
/// Constructed only via validated nonce-allocation/deserialization helpers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AeadNonce([u8; 24]);

/// 16-byte (128-bit) Poly1305 authentication tag.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AeadTag([u8; 16]);

/// Opaque, non-Copy, non-Clone, non-Serializable AEAD key context bound to
/// a single workspace and a single cryptographic purpose.
/// Implements `ZeroizeOnDrop`; `Debug` is redacted.
pub struct StorageAeadContext { /* private fields: cipher/key + purpose + workspace_id */ }

/// Narrow AEAD operations exposed to `ark-storage`.
impl StorageAeadContext {
    /// Authenticate `aad` and encrypt `plaintext` under `nonce`.
    /// Returns `(ciphertext, tag)` or a sanitized `AeadError`.
    pub fn seal(
        &self,
        nonce: &AeadNonce,
        aad: &CanonicalStorageAad,
        plaintext: &[u8],
    ) -> Result<(Vec<u8>, AeadTag), AeadError>;

    /// Verify `tag` over `aad` and `ciphertext` under `nonce`, returning
    /// plaintext wrapped in `Zeroizing<Vec<u8>>` ONLY on full tag verification.
    /// Fails closed with `AeadError::AuthenticationFailed` on any mismatch.
    pub fn open(
        &self,
        nonce: &AeadNonce,
        aad: &CanonicalStorageAad,
        ciphertext: &[u8],
        tag: &AeadTag,
    ) -> Result<Zeroizing<Vec<u8>>, AeadError>;
}
```

### 2.2 API Safety Guarantees

- **No Raw Key Exposure:** `StorageAeadContext` has no `.as_bytes()`, `.into_bytes()`, `Serialize`, `Clone`, or `Copy` implementation. Storage cannot inspect, log, serialize, or copy key material.
- **No Unauthenticated Plaintext Release:** `open()` verifies the Poly1305 tag before returning plaintext. If authentication fails, any intermediate buffer is zeroized and dropped before returning `Err(AeadError::AuthenticationFailed)`.
- **Explicit Bounds:** `seal()` and `open()` enforce a maximum record payload size (`MAX_AEAD_PLAINTEXT_LEN`, to be finalized with Storage chunk sizing, e.g., `<= 4 MiB`) prior to allocation to prevent OOM DoS from untrusted record headers.
- **Purpose Binding at Context Level:** A `StorageAeadContext` created for `JournalRecord` cannot open a `DataChunk` or `ManifestMetadata` record because both its derived subkey and its `CanonicalStorageAad` domain tag are strictly bound to its purpose.

---

## 3. Key Context Ownership & Prevention of Direct Storage Access to Raw Keys

1. **Key Hierarchy Ownership (`ark-crypto`):**
   - `ark-crypto` owns key derivation (`Argon2id` -> KEK; `HKDF-SHA-256` -> purpose-separated subkeys) and constructs `StorageAeadContext` instances inside `ark-crypto` from an authenticated, unlocked workspace root key handle.
2. **Storage Layer Boundary (`ark-storage`):**
   - `ark-storage` holds opaque `StorageAeadContext` handles (or borrows them for the duration of an unlocked session).
   - `ark-storage` **never** receives `[u8; 32]` raw keys, KEKs, or master keys, and **never** calls `Hkdf` or `XChaCha20Poly1305::new` directly.
3. **Session Lock / Teardown:**
   - When a workspace locks or a session terminates, the owning coordinator drops all `StorageAeadContext` handles, triggering `ZeroizeOnDrop` on the underlying key schedule.

---

## 4. Purpose Separation: Data Chunk, Manifest/Metadata, and Journal

In alignment with `docs/security/HKDF_DOMAIN_SEPARATION_CONTRACT.md` (`ARK-SEC-016`), Storage records are cryptographically isolated into three distinct AEAD key domains derived via `HKDF-SHA-256`:

| Storage Record Domain | `HkdfKeyPurpose` | Canonical HKDF `info` Label | AEAD Context Role |
| :--- | :--- | :--- | :--- |
| **Data Chunk** | `HkdfKeyPurpose::FileKey` | `"ARK/v1/file-key"` | Authenticates & encrypts immutable file content chunks |
| **Manifest / Metadata** | `HkdfKeyPurpose::MetadataKey` | `"ARK/v1/metadata-key"` | Authenticates & encrypts workspace manifest, directory/file index, and chunk maps |
| **Journal / WAL Record** | `HkdfKeyPurpose::JournalKey` *(new purpose to add in ST-06 implementation)* | `"ARK/v1/journal-key"` | Authenticates & encrypts write-ahead log (WAL) / transaction journal records |

> **Note on `JournalKey`:** The existing KDF registry (`docs/security/HKDF_DOMAIN_SEPARATION_CONTRACT.md`) defines `WorkspaceKey`, `ProjectKey`, `FileKey`, `MetadataKey`, `AuditKey`, and `RecoveryKey`. Adding `JournalKey` (`"ARK/v1/journal-key"`) keeps journal/WAL records cryptographically isolated from both `MetadataKey` and `AuditKey` so a journal record can never be replayed as a committed manifest or audit entry.

---

## 5. Canonical Associated Data (AAD) Fields & Generation Binding

Every `seal()` and `open()` call requires a `CanonicalStorageAad` serialized deterministically (fixed-order, big-endian, length-prefixed where variable, no optional ambiguity, no trailing bytes) inside `ark-crypto`.

### 5.1 Mandatory Canonical AAD Fields

| # | Field | Type / Width | Binding Purpose |
| :---: | :--- | :--- | :--- |
| 1 | `aad_schema_version` | `u16` (BE) | Prevents cross-version AAD ambiguity (initial value: `1`) |
| 2 | `storage_format_version` | `u16` (BE) | Binds ciphertext to `ark_core::versions::StorageFormatVersion` (prevents format downgrade) |
| 3 | `metadata_schema_version` | `u16` (BE) | Binds ciphertext to `ark_core::versions::MetadataSchemaVersion` |
| 4 | `crypto_suite_id` | `u16` (BE) | Binds ciphertext to the exact suite (`XChaCha20-Poly1305` = fixed registry ID; prevents suite downgrade) |
| 5 | `workspace_id` | `[u8; 16]` | Binds ciphertext to `ark_core::ids::WorkspaceId` (prevents cross-workspace transplant) |
| 6 | `record_purpose_tag` | `u8` | Distinguishes `DataChunk (1)`, `ManifestMetadata (2)`, `JournalRecord (3)` |
| 7 | `object_id` | `[u8; 16]` | `FileId` for Data Chunks; `TransactionId` for Journal Records; fixed zeroed sentinel for Workspace Manifest |
| 8 | `workspace_or_manifest_generation` | `u64` (BE) | Binds Manifest/Journal records to the exact Workspace/Manifest generation (`0` for immutable Data Chunks reused across file generations) |
| 9 | `record_generation` | `u64` (BE) | Immutable physical Record Generation (per ADR-0006 Section 4) |
| 10 | `chunk_or_record_index` | `u64` (BE) | Chunk index within file (for Data Chunks) or WAL sequence number (for Journal Records); `0` for Manifest |
| 11 | `critical_flags` | `u32` (BE) | Interpretation-critical header flags from ADR-0006 |

### 5.2 Relationship to Workspace, File, and Record Generations (ADR-0006 Alignment)

- **Data Chunks:** Bound to `(workspace_id, file_id, record_generation, chunk_index)`. They are intentionally **not** bound to the mutable `file_generation` so unchanged immutable chunks can be safely referenced by a newer `file_generation` without re-encryption, while the authenticated Manifest explicitly binds each `(file_id, file_generation, chunk_index)` to the exact expected `record_generation`.
- **Manifest / Metadata:** Bound to `(workspace_id, manifest_generation, record_generation)`.
- **Journal / WAL Records:** Bound to `(workspace_id, transaction_id, workspace_generation, record_generation, wal_seq)`.

---

## 6. Nonce Uniqueness Policy & Durable Reservation Before Use

Reusing a `(key, nonce)` pair under XChaCha20-Poly1305 catastrophically compromises both confidentiality (keystream XOR leakage) and Poly1305 authentication key recovery.

### 6.1 Nonce Construction & Reservation Protocol

1. **Structured 192-bit Nonce Layout:**
   - Bytes `0..8`: `epoch_id` (`u64` BE) — monotonically incremented on every workspace restore, clone re-key, or crash recovery boundary.
   - Bytes `8..16`: `nonce_counter` (`u64` BE) — strictly monotonic per-epoch counter allocated from a durably reserved range.
   - Bytes `16..24`: `csprng_salt` (`[u8; 8]`) — 64 bits of fresh OS-CSPRNG randomness per reservation batch (defense-in-depth).
2. **Durable Reservation-Before-Use (WAL / Metadata High-Water Mark):**
   - Before encrypting any record in a session, `ark-storage` MUST durably persist (with `fsync` / `FlushFileBuffers` per `ST-23`) a reserved counter ceiling `next_reserved_counter = current_high_water_mark + BATCH_SIZE` (e.g., `BATCH_SIZE = 1024`) into the authenticated workspace state/journal.
   - In-memory encryption may only consume counters strictly below the durably persisted `next_reserved_counter`.
   - On crash or unclean shutdown, any unused counters in the previous batch are **abandoned**; the next startup resumes at `next_reserved_counter` (or increments `epoch_id`), guaranteeing that a crashed write's nonce can never be reissued.
   - Exhaustion of `u64::MAX` in either `nonce_counter` or `epoch_id` fails closed (`AeadError::NonceExhausted`) and requires full workspace re-keying.

---

## 7. Crash Recovery Behavior: Valid Prior Ciphertext Replay vs. New Encryption

1. **Replaying Committed/Valid Ciphertext During Recovery:**
   - During WAL replay (`ST-13`), `ark-storage` only **opens** (authenticates and decrypts) existing journal/manifest records using their stored `(nonce, aad, ciphertext, tag)`.
   - Re-reading or re-applying an already-sealed, validly authenticated record during crash recovery does **not** perform new encryption and therefore does **not** risk nonce reuse.
2. **New Encryption During or After Recovery (e.g., Checkpoint / Compensation Record):**
   - Any **new** ciphertext written during or after recovery MUST use a freshly reserved nonce strictly above the durably persisted high-water mark (and preferably after advancing `epoch_id` on unclean recovery).
   - Storage MUST NEVER overwrite or re-encrypt a partially written record in place with the same nonce.

---

## 8. Restore & Clone Policy (Preventing Unsafe Key/Nonce Reuse)

Cloning a workspace directory/container on disk or restoring an older backup snapshot creates two divergent timelines that share the same root key and historical `nonce_counter` high-water mark. If both copies continue encrypting under the same key and counter sequence, `(key, nonce)` reuse is guaranteed.

### 8.1 Mandatory Restore & Clone Safeguards

1. **Clone / Fork Operation:**
   - A supported ARK workspace clone MUST generate a **new `WorkspaceId`** and derive/rotate to a **fresh workspace master key** (and fresh Argon2id salt) so the cloned workspace never shares AEAD keys with the source.
2. **Backup Restore Operation:**
   - Restoring a workspace from a backup snapshot MUST either:
     - Rotate the workspace master key (re-wrap/re-key) before accepting new writes, **OR**
     - Advance `epoch_id` to a value strictly greater than any previously used epoch (or generate a fresh random 64-bit `epoch_id` combined with a fresh `csprng_salt` if key rotation is deferred, with full key rotation strongly preferred for production).
3. **Host-Level Copy Limitation (Honest Boundary):**
   - If a user copies raw workspace files at the OS filesystem level outside ARK and runs both copies concurrently on separate machines without ARK's knowledge, ARK cannot detect the external fork. The 64-bit `csprng_salt` component in the 192-bit XChaCha20 nonce provides defense-in-depth against accidental collision across uncoordinated forks, but ARK explicitly documents host-level silent VM/disk cloning as an environmental boundary requiring external discipline.

---

## 9. Secret-Safe Errors & Zeroization Limitations

### 9.1 Sanitized `AeadError` Taxonomy (`ARK-SEC-028`)

`AeadError` is a fieldless enum with fixed static `Display` messages. It **never** embeds plaintext, ciphertext, nonces, AAD values, tags, or key bytes:

- `AeadError::AuthenticationFailed` — tag verification failed or AAD/nonce mismatch (intentionally indistinguishable from tampering vs. wrong key).
- `AeadError::PayloadTooLarge` — plaintext or ciphertext exceeds `MAX_AEAD_PLAINTEXT_LEN`.
- `AeadError::InvalidNonce` — malformed nonce encoding.
- `AeadError::NonceExhausted` — counter/epoch space exhausted; re-key required.
- `AeadError::EncryptionFailed` — internal cipher failure.

### 9.2 Explicit Zeroization Guarantees & Limitations

- **Guaranteed by `ark-crypto`:**
  - `StorageAeadContext` implements `ZeroizeOnDrop` (via `chacha20poly1305`'s `zeroize` feature).
  - Plaintext returned by `open()` is wrapped in `Zeroizing<Vec<u8>>`.
  - Failed `open()` calls zeroize any temporary decrypted buffer before returning `Err`.
- **Explicitly NOT Guaranteed (Residual Risks):**
  - Borrowed `plaintext: &[u8]` slices passed into `seal()` cannot be zeroized by `ark-crypto`; callers must scrub their own buffers.
  - CPU registers, SIMD vector lanes (AVX2/SSE2/NEON), stack frames spilled during preemption, OS swap/pagefile, hibernation files, and crash dumps are **not** guaranteed to be erased by userspace `zeroize`.
  - `Vec<u8>` reallocation in caller code outside `Zeroizing` may leave stale plaintext copies on the heap.

---

## 10. Required KAT, Fuzz, and Negative Test Evidence (Before Implementation Sign-Off)

Before any `ST-06` implementation PR in `crates/ark-crypto` can be merged, it MUST include:

1. **Authoritative Known-Answer Tests (KAT):**
   - IETF `draft-irtf-cfrg-xchacha` Section A.3.1 official XChaCha20-Poly1305 test vector (key, 24-byte nonce, AAD, plaintext, expected ciphertext, and expected 16-byte Poly1305 tag).
   - Cross-implementation HKDF `JournalKey` (`"ARK/v1/journal-key"`) KAT vector.
2. **Negative & Tamper Tests:**
   - Single-bit flip in ciphertext, tag, nonce, or **any** single field of `CanonicalStorageAad` (`workspace_id`, `record_generation`, `chunk_or_record_index`, `storage_format_version`, `crypto_suite_id`, `record_purpose_tag`) MUST fail with `AeadError::AuthenticationFailed`.
   - Cross-purpose misuse (e.g., sealing with `DataChunk` context and opening with `ManifestMetadata` or `JournalRecord` context) MUST fail closed.
   - Oversized payload rejection (`PayloadTooLarge`) prior to allocation.
   - Sentinel secret non-leakage in `Display` and `Debug` for `AeadError` and `StorageAeadContext`.
3. **Fuzzing Targets (`fuzz/`):**
   - `fuzz_aead_aad_and_open`: Feeds arbitrary untrusted `(aad_bytes, nonce, ciphertext, tag)` into `CanonicalStorageAad` parsing and `open()`, asserting zero panics, bounded memory allocation, and fail-closed rejection.
4. **Remaining Open Gates / Limitations:**
   - Exact `MAX_AEAD_PLAINTEXT_LEN` and chunk size alignment depend on `ADR-0006` / Storage format schema finalization (`ST-02`).
   - Durable nonce high-water mark persistence depends on `ST-13` (Journal/WAL) and `ST-23` (Durable I/O).
   - This contract does **not** provide anti-rollback protection against an attacker replacing the entire workspace container with an older validly authenticated snapshot (per ADR-0006 Section 2).
