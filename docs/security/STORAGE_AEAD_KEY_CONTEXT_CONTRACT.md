# ARK Storage AEAD & Key-Context Cryptographic Contract (`[ST-06]`)

- **Status:** Design approved by Systems/Storage and Security Validation in merged [PR #124](https://github.com/RhinoGuard/ARK/pull/124). #76 remains open for implementation evidence and cross-contract reconciliation. New clarifications below are submitted for owner review.
- **Issue:** [ST-06 / Issue #76](https://github.com/RhinoGuard/ARK/issues/76) (Parent: [ST-00 / Issue #70](https://github.com/RhinoGuard/ARK/issues/70))
- **Accountable Owner:** Saleh (`@ZeroTrace79`) — Crypto Subsystem
- **Required Reviewers:** Elman (`@ElmanCod110`), Ali (`@alieliteworks-debug`)
- **Related Documents:** `docs/cryptography/CRYPTOGRAPHY.md`, `docs/decisions/ADR-0005-core-foundation.md`, `docs/decisions/ADR-0006-versioned-storage-envelope.md` (Proposed), `docs/security/HKDF_DOMAIN_SEPARATION_CONTRACT.md`, `docs/security/ARGON2ID_SECURITY_CONTRACT.md`
- **Relevant Invariants:** `ARK-SEC-013` through `ARK-SEC-020`, `ARK-SEC-027`, `ARK-SEC-028`, `ARK-SEC-030`, `ARK-SEC-031`

> **Scope Discipline & Non-Implementation Notice:**
> PR #124 records design acceptance. Production issuance requires the #78 allocator, a verified #93 durability capability and an independently reviewed bootstrap path. Persistent format choices remain with their owning contracts.

---

## 1. Upstream Rust Implementation Selection, Version & Features

### 1.1 Selected Crate, Exact Version, and Features

To satisfy ARK's accepted primitive family (`XChaCha20-Poly1305`) without home-grown cryptography or custom streaming constructions, `ark-crypto` proposes the following upstream RustCrypto crate:

| Crate | Exact Version Pin | Enabled Features | `default-features` | License |
| :--- | :--- | :--- | :---: | :--- |
| **`chacha20poly1305`** | `=0.10.1` (workspace MSRV 1.85 compatible) | `["alloc"]` | `false` | Apache-2.0 / MIT |

### 1.2 Selection Rationale

1. **Ecosystem Consistency & Auditability:** `chacha20poly1305` is maintained by the `RustCrypto` organization (the same upstream authority already vetted for `argon2`, `hkdf`, `sha2`, and `zeroize` in `ark-crypto`). It has undergone independent third-party security audits (NCC Group) and is widely deployed in production Rust systems.
2. **192-bit Extended Nonce (`XChaCha20Poly1305`):** XChaCha20-Poly1305 uses a 24-byte (192-bit) nonce, eliminating the small-nonce birthday bound of 96-bit ChaCha20-Poly1305 / AES-GCM and providing strong defense-in-depth alongside ARK's deterministic/reserved nonce policy (Section 6).
3. **Strict Feature Minimization (`default-features = false`):**
   - `alloc`: Enables allocating `encrypt`/`decrypt` convenience paths if needed alongside buffer-oriented `encrypt_in_place_detached` / `decrypt_in_place_detached` while keeping the crate `no_std`-friendly in its core logic.
   - The selected release has no public `zeroize` feature. Use the workspace `zeroize` dependency for ARK-owned secret buffers and verify the cipher drop behavior separately in ST-07.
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

/// Move-only capability minted by the trusted reservation allocator.
/// Private fields; no public constructor, Clone, Copy, or deserialization.
pub struct ReservedNonce { /* key scope, writer lease, counter, nonce */ }

/// Opaque, non-Copy, non-Clone, non-Serializable AEAD key context bound to
/// a single workspace and a single cryptographic purpose.
/// Implements `ZeroizeOnDrop`; `Debug` is redacted.
pub struct StorageAeadContext { /* private fields: cipher/key + purpose + workspace_id + key_epoch + active writer scope */ }

/// Narrow AEAD operations exposed to `ark-storage`.
impl StorageAeadContext {
    /// Authenticate `aad` and encrypt `plaintext` using one reservation.
    /// Returns `(stored_nonce, ciphertext, tag)` or a sanitized `AeadError`.
    pub fn seal(
        &self,
        reservation: ReservedNonce,
        aad: &CanonicalStorageAad,
        plaintext: &[u8],
    ) -> Result<(AeadNonce, Vec<u8>, AeadTag), AeadError>;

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
   - When a workspace locks or a session terminates, the owning coordinator drops all `StorageAeadContext` handles, wiping ARK-owned key storage and dropping the cipher.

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
| 7 | `record_id` | 16 bytes | Immutable physical record selected by the authenticated reference |
| 8 | `record_generation` | u64 BE | Immutable physical generation |
| 9 | `key_epoch` | u64 BE | Explicit key generation, checked against the selected key context for every purpose |
| 10 | `critical_flags` | u32 BE | Reject unknown critical flags |
| 11 | purpose-specific fields | ordered by the table below | Selected exclusively by the authenticated purpose tag |

### 5.2 Typed purpose-specific suffix

| Variant | Required fields in encoding order |
|---|---|
| DataChunk | FileId (16 bytes), chunk index (u64 BE) |
| ManifestMetadata | ManifestGeneration (u64 BE) |
| JournalRecord | TransactionId (16 bytes), WorkspaceGeneration (u64 BE), ManifestGeneration (u64 BE), JournalSequence (u64 BE) |

Use distinct typed constructors with private fields. A variant admits exactly its listed suffix. Reject missing, extra, duplicate, out-of-domain or trailing fields and mismatched purpose, key epoch or workspace before releasing plaintext. An index of zero represents the first chunk where valid. Never encode an absent field as zero. Validate identifiers, supported versions, generation relationships and bounds against the approved Storage schema. Numeric field widths here are proposed for owner review.

For a chunk, build expected AAD from the authenticated pinned manifest reference, including record ID, immutable generation and chunk coordinate. The manifest binds the mutable FileGeneration to that reference; unchanged chunks can be reused across logical revisions. For a manifest, use the expected root descriptor. For journal entries, require agreement with #100/#101 on the meaning of the two generation fields for each entry kind before the codec is frozen. Verify transaction parent/target transitions against authenticated journal contents. A nonce epoch never supplies the key_epoch field.

---

## 6. Nonce Uniqueness Policy & Durable Reservation Before Use

Reusing a `(key, nonce)` pair under XChaCha20-Poly1305 catastrophically compromises both confidentiality (keystream XOR leakage) and Poly1305 authentication key recovery.

### 6.1 Nonce Construction & Reservation Protocol

1. **Structured 192-bit Nonce Layout:**
   - Bytes `0..8`: `epoch_id` (`u64` BE) — allocator namespace fixed for the active key generation.
   - Bytes `8..16`: unique counter (u64 BE).
   - Bytes `16..24`: fresh eight-byte salt shared within one reservation batch.

2. **Entropy boundary.** The trusted writer-side reservation allocator owns a direct dependency on the OS randomness adapter `getrandom::fill` (getrandom 0.3 API, OS-backed targets only). Fill the entire eight-byte salt before reserving each batch. On error discard the buffer and return a fieldless reservation failure without issuing a token or ciphertext. No fallback, test RNG in production, or implicit RNG in the cipher. For #78 the proposed manifest entry is `getrandom = { version = "=0.3.4", default-features = false, features = [] }`. Use the default OS backend without custom cfg, legacy override or application fallback. The supported target scope is native Windows 10+ (ProcessPrng), Linux (getrandom, with the crate's initialized kernel-device fallback where available) and macOS (getentropy). Entropy and storage durability are separate capabilities; platform qualification requires tests on the actual targets. See the [versioned backend matrix](https://docs.rs/getrandom/0.3.4/getrandom/) and [feature list](https://docs.rs/crate/getrandom/0.3.4/features).

3. **Reservation authority.** One exclusive, fenced writer per workspace/key scope serializes reservations across threads, processes and handles. While holding that lease, load the authenticated exclusive ceiling H, check addition for overflow, and durably commit H+B before issuing any counters in [H,H+B). Storage supplies the ST-23 persistence backend to the trusted allocator; ordinary record writers cannot import ranges, construct tokens or attest durability themselves. The reservation metadata must be authenticatable and publishable without first sealing a record from the batch it reserves. ST-08 must demonstrate this bootstrap path. Ambiguous persistence or lease loss invalidates the allocator and all outstanding tokens; reopen and recover the durable ceiling before resuming.

4. **Single use.** Only the allocator inside the trusted Crypto boundary constructs a ReservedNonce. Its synchronized cursor advances before a token escapes. seal consumes the token by value, verifies its active writer lease, workspace, purpose and key generation, and burns the counter on every outcome. Keep the lease valid throughout sealing. Bytes parsed from disk are usable only with open. On restart discard the old batch and start the next reservation at the recovered exclusive ceiling. Exhaustion fails closed.

---

## 7. Crash Recovery Behavior: Valid Prior Ciphertext Replay vs. New Encryption

1. **Replaying Committed/Valid Ciphertext During Recovery:**
   - During WAL replay (`ST-13`), `ark-storage` only **opens** (authenticates and decrypts) existing journal/manifest records using their stored `(nonce, aad, ciphertext, tag)`.
   - Re-reading or re-applying an already-sealed, validly authenticated record during crash recovery does **not** perform new encryption and therefore does **not** risk nonce reuse.
2. **New Encryption During or After Recovery (e.g., Checkpoint / Compensation Record):**
   - Any **new** ciphertext written during or after recovery MUST use a freshly reserved nonce from a newly committed range beginning at the recovered exclusive ceiling.
   - Storage MUST NEVER overwrite or re-encrypt a partially written record in place with the same nonce.

---

## 8. Restore & Clone Policy (Preventing Unsafe Key/Nonce Reuse)

Cloning a workspace directory/container on disk or restoring an older backup snapshot creates two divergent timelines that share the same root key and historical `nonce_counter` high-water mark. If both copies continue encrypting under the same key and counter sequence, counter ranges can overlap and the salt alone cannot establish uniqueness.

### 8.1 Mandatory Restore & Clone Safeguards

1. **Clone / Fork Operation:**
   - A supported ARK workspace clone MUST generate a **new `WorkspaceId`** and derive/rotate to a **fresh workspace master key** (and fresh Argon2id salt) so the cloned workspace never shares AEAD keys with the source.
2. **Backup Restore Operation:**
   - Open restored or possibly rolled-back state read-only. Before any new seal, install fresh independent workspace master key material, derive fresh write keys, and durably publish the new key generation and its allocator state under exclusive ownership. Rewrapping the previous master key or incrementing a restored epoch cannot satisfy this requirement. Historical contexts permit authenticated reads only. A crash during rotation leaves writes disabled until recovery verifies a completed transition. This proposal has no same-key restore exception.
3. **Host-Level Copy Limitation (Honest Boundary):**
   - If a user copies raw workspace files at the OS filesystem level outside ARK and runs both copies concurrently on separate machines without ARK's knowledge, ARK cannot detect the external fork. Such a copy has no supported same-key write mode. Known or suspected copies must stay read-only through fresh-key rotation; undetectable external forks remain outside the guarantee.

---

### 8.2 Collision budget across forks

Condition on the same effective key, allocator epoch and overlapping counters. Two independently salted batches collide with probability 2^-64, regardless of how many counter positions they share. For n independent branches each reserving the same interval once, the exact probability is 1 − ∏(1 − i/2^64), i = 0 … n−1. The union bound is n(n−1)/2^65: at n = 1,000,000 it is about 2.71 × 10^-8. At n = 2^32 the birthday approximation gives 39.35%. For multiple batches count overlapping batch pairs once per pair. Disjoint counters cannot collide within an epoch. A cloned live allocator or repeated RNG state invalidates independence and can repeat an entire nonce with certainty.

Consequently the salt contributes no uniqueness credit to supported forks or restores. Retain the reviewed nonce layout, require independent write keys for every supported divergent timeline, fence old writers, and withhold tokens whenever lineage or durable reservation is uncertain.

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
  - `StorageAeadContext` implements `ZeroizeOnDrop` for its owned secret material; in the pinned upstream [cipher implementation](https://docs.rs/chacha20poly1305/0.10.1/src/chacha20poly1305/lib.rs.html), `Drop` calls `self.key.as_mut_slice().zeroize()` and the cipher implements `ZeroizeOnDrop`. This evidence covers the stored key; transient round state and machine-level copies have separate lifetimes.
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
   - Test entropy failure, uncertain flush, restart at the exclusive ceiling, concurrent reservations, lease revocation, overflow and restore before/during/after key rotation. Compile-fail cases must reject copied, deserialized, reused or caller-constructed seal tokens. Exercise wrong key epoch, swapped record IDs, invalid variant suffixes and unchanged-chunk reuse across FileGeneration changes.
   - Oversized payload rejection (`PayloadTooLarge`) prior to allocation.
   - Sentinel secret non-leakage in `Display` and `Debug` for `AeadError` and `StorageAeadContext`.
3. **Fuzzing Targets (`fuzz/`):**
   - `fuzz_aead_aad_and_open`: Feeds arbitrary untrusted `(aad_bytes, nonce, ciphertext, tag)` into `CanonicalStorageAad` parsing and `open()`, asserting zero panics, bounded memory allocation, and fail-closed rejection.
4. **Remaining Open Gates / Limitations:**
   - Exact `MAX_AEAD_PLAINTEXT_LEN` and chunk size alignment depend on `ADR-0006` / Storage format schema finalization (`ST-02`).
   - Durable nonce high-water mark persistence requires #78 and #93 evidence, including cross-process fencing, authenticated bootstrap metadata and a verified durable barrier. An in-memory test double cannot authorize writes.
   - This contract does **not** provide anti-rollback protection against an attacker replacing the entire workspace container with an older validly authenticated snapshot (per ADR-0006 Section 2).
