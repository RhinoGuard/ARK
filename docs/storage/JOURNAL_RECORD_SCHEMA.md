# ARK Storage Journal Record Schema

**Status:** PROPOSED — complete specification submitted for cross-subsystem review (`ST-13.1` / Issue `#100`).  
**Parent Issue:** [`#83` (`ST-13`)](https://github.com/RhinoGuard/ARK/issues/83)  
**Deliverable For:** [`#100` (`ST-13.1`)](https://github.com/RhinoGuard/ARK/issues/100)  
**Accountable Owner:** Ali / `@alieliteworks-debug`  
**Required Reviewers:** Saleh / `@ZeroTrace79` (Crypto purpose, AAD, and nonce lifecycle); Elman / `@ElmanCod110` (generation, manifest, and durable I/O integration)  
**Baseline:** `main` at `d35fcae48a` (`2026-12-15`)  
**Related Specifications:** [STORAGE_ARCHITECTURE.md](STORAGE_ARCHITECTURE.md), [STORAGE_AND_RECOVERY.md](STORAGE_AND_RECOVERY.md), [TRANSACTION_STATE_MACHINE.md](TRANSACTION_STATE_MACHINE.md), `ADR-0006` (proposed in PR `#123`)

> **Reviewability & Open-Contract Boundary:** This document defines the logical authenticated journal record schema for `ST-13` review. It **does not** select an AEAD cipher, freeze AAD byte layout, define nonce reservation mechanics, freeze binary field widths, or claim platform flush semantics. Upstream contracts in **`ST-06` (`#76`)**, **`ST-08` (`#78`)**, **`ST-23` (`#93`)**, **`ST-02` (`#72` / `ADR-0006`)**, and **`ST-03` (`#73`)** remain **OPEN** until explicitly approved by their owning maintainers.

---

## 1. Purpose and Security Boundaries

The ARK Storage journal (Write-Ahead Log / WAL) provides an authenticated, ordered, bounded record stream sufficient to:

1. Distinguish committed workspace generations from incomplete or interrupted writes.
2. Replay every committed transaction deterministically and idempotently during crash recovery (`ST-15`).
3. Detect tampering, record substitution, sequence gaps, replayed records, and mid-log corruption (`ST-16`).

### Explicit Non-Capabilities and Exclusions

- The journal **must never** serialize passwords, raw master keys, raw data-encryption keys, nonce secrets, or recovery secrets.
- An unauthenticated framing header **must never** be treated as trusted authority for file identity, generation, or payload interpretation.
- Local journal authentication does **not** prevent an attacker with filesystem write access from replacing the entire workspace container with an older valid snapshot (anti-rollback requires an external trusted state anchor, which is deferred).

---

## 2. Core Identifiers and Monotonicity Rules

All persisted journal records are bound to the following logical identifiers (aligned with `ADR-0006` Section 4):

| Identifier | Semantics | Monotonicity / Uniqueness Rule | Status |
|---|---|---|---|
| `workspace_id` | Stable opaque workspace identity | Must match the authenticated workspace envelope and manifest | Required; wire width OPEN (`#72`/`#73`) |
| `format_version` | Storage physical framing version | Must match a locally supported version; unknown versions fail closed | Required; encoding OPEN (`#72`/`#73`) |
| `journal_seq` | Logical position of a record in the journal stream | Strictly monotonic (`N, N+1, ...`), gap-free across valid records | Required; initial index (`0` vs `1`) OPEN for `#73` |
| `tx_id` | Transaction identifier | Strictly monotonic per workspace; never reused for a new transaction | Required |
| `parent_manifest_generation` | Committed manifest generation before `tx_id` | Must equal the active committed generation when `tx_id` begins | Required |
| `target_manifest_generation` | Manifest generation produced if `tx_id` commits | Must equal `parent_manifest_generation + 1` (checked arithmetic) | Required |
| `file_id` | Stable opaque logical file identity | Distinct from mutable path/name | Required (`ST-04`) |
| `file_generation` | Logical revision of a file object | Increments on logical file mutation; distinct from record generation | Required (`ADR-0006`) |
| `record_generation` | Immutable physical generation of a chunk/metadata record | Never mutated in place; bound explicitly in chunk references | Required (`ADR-0006`) |
| `key_epoch` | Key-rotation / epoch identifier from Crypto lifecycle | Authenticated explicitly as Field 9 (`u64 BE`) in `CanonicalStorageAad` (`#76` / PR `#124`) and checked against the active key context; a nonce `epoch_id` never substitutes for `key_epoch` | Lifecycle **OPEN** (`#78`) |

---

## 3. Record Framing, Encoding, and Resource Bounds

### 3.1 Two-Layer Framing Boundary

Every journal record is separated into:

1. **Minimal Unauthenticated Outer Framing (Bootstrap Only):**
   - Contains only the minimum fields needed to read a bounded candidate record from disk (e.g., `record_magic`, `outer_payload_len`) and detect an incomplete terminal write.
   - `outer_payload_len` **must** be checked against `MAX_JOURNAL_RECORD_BYTES` before any heap allocation or buffer slice.
   - Zero-length, under-minimum, or oversized lengths are rejected immediately.
2. **Authenticated Inner Record Payload:**
   - Protected by the approved AEAD construction (`#76`) using the dedicated **`journal` key-purpose context** (distinct from `data` and `metadata` purposes).
   - Must authenticate both the record body and the canonical interpretation context (see Section 5).
   - Plaintext/decoded operation fields **must not** be exposed or applied before AEAD tag verification succeeds.

### 3.2 Canonical Encoding Rules

Consistent with `STORAGE_ARCHITECTURE.md` Section 7 and `ADR-0006` Section 2:

- Every authenticated field and AAD input has one deterministic, platform-independent canonical encoding.
- Duplicate fields, non-canonical integer representations, unknown critical flags, non-zero reserved bits, and trailing unread bytes inside a record **must** fail closed.
- Arithmetic on lengths, offsets, counts, and generations **must** use checked operations (`checked_add`, `checked_mul`).

### 3.3 Symbolic Resource Bounds

Exact numeric constants remain **OPEN** pending `#73` (codec) and `#92` (benchmarks), but the schema requires enforced upper bounds for:

- `MAX_JOURNAL_RECORD_BYTES`: maximum bytes in a single journal record.
- `MAX_OPS_PER_TX`: maximum `TxOp` records permitted in one transaction.
- `MAX_TX_IN_FLIGHT`: `1` active writer transaction in v1 (`ST-17`).
- `MAX_JOURNAL_SCAN_RECORDS` / `MAX_JOURNAL_BYTES`: bounded recovery scan and replay budget (`ST-15`).

---

## 4. Journal Record Types

The journal schema defines five logical record kinds. Any unknown `record_kind` discriminator **must** fail closed.

### 4.1 `TxBegin`

Opens a transaction against an exact committed parent generation.

| Field | Description | Validation Rule |
|---|---|---|
| `record_kind` | `TxBegin` | Must be the first record for `tx_id` |
| `journal_seq` | Monotonic journal sequence number | Must equal `prev_seq + 1` |
| `tx_id` | New transaction identifier | Must be `> last_seen_tx_id` (no reuse) |
| `parent_manifest_generation` | Expected base committed generation | Must equal current committed generation |
| `target_manifest_generation` | Target generation if committed | Must equal `parent_manifest_generation + 1` |
| `writer_lease_epoch` | Opaque single-writer lease token (`ST-17`) | Binds transaction to active writer ownership |

### 4.2 `TxOp` (Operation Record)

Records one deterministic state mutation belonging to an open `tx_id`. Every `TxOp` references immutable encrypted chunk/metadata records that have already been produced via the approved Crypto API (`#76`/`#78`).

| Field | Description | Validation Rule |
|---|---|---|
| `record_kind` | `TxOp` | `tx_id` must be open (after `TxBegin`, before `TxCommit`/`TxAbort`) |
| `journal_seq` | Monotonic journal sequence number | Must equal `prev_seq + 1` |
| `tx_id` | Owning transaction identifier | Must match active open `tx_id` |
| `op_index` | Zero-based operation index within `tx_id` | Strictly monotonic (`0, 1, ..., op_count - 1`), no gaps/duplicates |
| `op_kind` | Operation variant (`ChunkRefPut`, `FileMetaUpdate`, `NamespaceRename`, `NamespaceDelete`, `TruncateExtend`) | Unknown variants fail closed |
| `target_file_id` | Opaque logical file identity | Required for file/chunk operations |
| `target_file_generation` | Target logical file generation | Checked against `parent_manifest_generation` state |
| `op_payload` | Bounded operation-specific metadata (e.g., chunk coordinate, immutable `record_generation`, opaque record locator, plaintext byte length) | Must not contain raw keys or plaintext file content |

### 4.3 `TxCommit`

Records the commit decision for `tx_id`.

| Field | Description | Validation Rule |
|---|---|---|
| `record_kind` | `TxCommit` | `tx_id` must be open and not previously committed or aborted |
| `journal_seq` | Monotonic journal sequence number | Must equal `prev_seq + 1` |
| `tx_id` | Committed transaction identifier | Must match active open `tx_id` |
| `op_count` | Total `TxOp` records in `tx_id` | Must exactly match the count of validated `TxOp` records seen for `tx_id` |
| `final_op_seq` | `journal_seq` of the last `TxOp` (or `TxBegin` if empty is allowed) | Prevents silent truncation of intermediate `TxOp` records |
| `committed_manifest_generation` | Generation produced by this commit | Must equal `TxBegin.target_manifest_generation` |

**Durable Commit Rule (Non-Negotiable):**
- `TxCommit` **must not** be appended until all chunk/metadata records referenced by `tx_id`'s `TxOp` entries have crossed the platform `DataFlushBarrier` (`ST-23` / `ADR-0007`).
- A transaction **is not considered committed** until `TxCommit` itself has been flushed across `JournalFlushBarrier` (`ST-23` / `ADR-0007`).
- If `TxCommit` has been appended and `JournalFlushBarrier` fails or crashes, the outcome is **indeterminate** (`CommitOutcomeUnknown` in `TRANSACTION_STATE_MACHINE.md`), not proof of abort; caller success is prohibited and only recovery (`ST-15`/`ST-16`) resolves whether the transaction is committed or uncommitted.

### 4.4 `TxAbort`

Explicitly terminates an uncommitted transaction (for example, on caller cancellation or pre-commit write error).

| Field | Description | Validation Rule |
|---|---|---|
| `record_kind` | `TxAbort` | `tx_id` must be open; illegal after `TxCommit` |
| `journal_seq` | Monotonic journal sequence number | Must equal `prev_seq + 1` |
| `tx_id` | Aborted transaction identifier | Must match active open `tx_id` |
| `abort_code` | Typed, secret-safe reason category | Must not contain plaintext, keys, or paths |

> Note: If a process crashes before `TxCommit` is appended (or before writing `TxAbort`), recovery treats the open transaction as uncommitted/implicitly aborted. If a crash or `JournalFlushBarrier` failure occurs *after* `TxCommit` is appended, the transaction enters `CommitOutcomeUnknown` and recovery resolves the outcome by inspecting authenticated journal state.

### 4.5 `CheckpointMarker`

Records that a committed generation has been materialized into a validated, flushed, and atomically published manifest/index checkpoint (`ST-19`).

| Field | Description | Validation Rule |
|---|---|---|
| `record_kind` | `CheckpointMarker` | Must not be written while a transaction is open mid-commit |
| `journal_seq` | Monotonic journal sequence number | Must equal `prev_seq + 1` |
| `checkpoint_generation` | Published manifest/checkpoint generation | Must match the highest durably committed generation |
| `manifest_locator` | Opaque locator for the published manifest/index | Exact representation **OPEN** (`ADR-0006`) |
| `safe_reclaim_before_seq` | Sequence boundary below which journal records are superseded | Compaction (`ST-19`) may reclaim records `< safe_reclaim_before_seq` only after this marker is durable |

---

## 5. Cross-Owner Contract Interfaces (Explicitly OPEN)

### 5.1 Crypto / Key-Context Requirements (Review by Saleh / `@ZeroTrace79`)

The journal schema requires the following properties from `ST-06` (`#76`) and `ST-08` (`#78`), without prescribing their internal implementation:

1. **Separated Key Purpose:** Journal records must use the dedicated `HkdfKeyPurpose::JournalKey` (`"ARK/v1/journal-key"`) context defined in `#76` (PR `#124`), never shared with chunk `data` or `metadata` records.
2. **Authenticated Context (`CanonicalStorageAad` Alignment with `#76` / PR `#124`):** AEAD authentication for every journal record must bind the 11-field `CanonicalStorageAad` layout defined in `#76` (`201ff3e3`):
   - Common header fields: `aad_schema_version`, `storage_format_version`, `metadata_schema_version`, `crypto_suite_id`, `workspace_id`, `record_purpose_tag = JournalRecord (3)`, `record_id`, `record_generation`, **`key_epoch` (Field 9, `u64 BE`, checked against the selected key context — a nonce `epoch_id` never supplies `key_epoch`)**, and `critical_flags`.
   - `JournalRecord` typed suffix (Field 11): `TransactionId`, `WorkspaceGeneration`, `ManifestGeneration`, `JournalSequence`.
   - **Per-entry generation mapping (`#100`/`#101` ↔ `#76` reconciliation):**
     - `TxBegin`, `TxOp`, `TxAbort`: `WorkspaceGeneration` = `parent_manifest_generation` (base committed generation), `ManifestGeneration` = `target_manifest_generation` (`parent + 1`).
     - `TxCommit`: `WorkspaceGeneration` = `parent_manifest_generation`, `ManifestGeneration` = `committed_manifest_generation` (`target_manifest_generation`).
     - `CheckpointMarker`: `WorkspaceGeneration` = `checkpoint_generation`, `ManifestGeneration` = `checkpoint_generation` (and `TransactionId` = sentinel/checkpoint correlation ID as agreed with `#76`/`#73` before codec freeze).
3. **Crash-Safe Nonce Reservation:** If an append fails or crashes mid-write (leaving a partial terminal tail), the reserved nonce **must never** be reused on retry or restart (`#78`).

### 5.2 Manifest / Generation / Durable I/O Requirements (Review by Elman / `@ElmanCod110`)

1. **Generation Continuity:** `TxBegin.parent_manifest_generation` must match the latest published checkpoint or the latest replayed `TxCommit.committed_manifest_generation` during recovery.
2. **Committed-but-not-Checkpointed State:** If a crash occurs after `TxCommit` crosses `JournalFlushBarrier` and before `CheckpointMarker` is durable, recovery (`ST-15`) replays the committed `TxOp` sequence against the last durable checkpoint before opening the store.
3. **Platform Durability Barriers (`ST-23` / `#93`):** The exact OS primitives and platform caveats for `DataFlushBarrier`, `JournalFlushBarrier`, and `PublicationFlushBarrier` remain **OPEN** until `#93` is reviewed.

---

## 6. Open Decisions Register

| Item | Owning Issue / Owner | Why Kept Open |
|---|---|---|
| Exact binary field widths, endianness, and physical segment layout | `#72` (`ADR-0006`), `#73` / `@ElmanCod110` | Pending `ADR-0006` acceptance and canonical codec (`ST-03`) |
| Exact numeric upper bounds (`MAX_JOURNAL_RECORD_BYTES`, `MAX_OPS_PER_TX`, etc.) | `#73`, `#92` / `@ElmanCod110`, `@ZeroTrace79` | Pending codec and benchmark sizing |
| AEAD algorithm, `journal` key-purpose label, and exact AAD byte encoding | `#76` / `@ZeroTrace79` | Owned by Crypto (`ST-06`, PR `#124` under review) |
| Nonce reservation, key-epoch lifecycle, and post-crash retry behavior | `#78` / `@ZeroTrace79` | Owned by Crypto (`ST-08`) |
| Flush barrier primitives and platform durability capability matrix | `#93` / `@ElmanCod110` | Owned by Platform I/O (`ST-23`) |
