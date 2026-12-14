# ARK Storage Architecture

**Status:** PROPOSED — requires explicit review by the Storage, Crypto, and Security owners.  
**Scope:** Storage Foundation Sprint 01.  
**Baseline:** `main` at `e03367a9e0cbda94c76fa41dd88823d3a0f815a0` (2026-12-13).  
**Related requirements:** [STORAGE_AND_RECOVERY.md](STORAGE_AND_RECOVERY.md), [SECURITY_INVARIANTS.md](../architecture/SECURITY_INVARIANTS.md), [CRATE_BOUNDARIES_AND_DEPENDENCIES.md](../architecture/CRATE_BOUNDARIES_AND_DEPENDENCIES.md), [VERSIONING_AND_MIGRATION.md](../architecture/VERSIONING_AND_MIGRATION.md).

This document is an implementation proposal. It does not claim that encrypted Storage, AEAD, nonce management, journaling, recovery, or platform durability guarantees are implemented. Open choices must be resolved by the named owners and recorded in an ADR before they become persistent-format or security contracts.

## 1. Purpose and delivery target

ARK Storage provides durable, authenticated, encrypted persistence for a workspace. It is the authoritative source of committed workspace data. Runtime and filesystem components may later expose controlled working views, but those views are not the durable source of truth.

Sprint 01 targets a usable Storage Foundation: bounded format parsing, manifest and chunk metadata, encrypted random-access chunk I/O, an authenticated journal, a documented commit boundary, deterministic crash recovery, concurrency rules, integrity checks, fault-injection tests, and measurable performance baselines.

The seven-day target is a team delivery window, not a reason to waive an acceptance gate. If a security-critical prerequisite is not reviewed or does not have evidence, the dependent implementation remains blocked or explicitly experimental.

## 2. Goals

- Store workspace content and security-critical metadata in authenticated encrypted form.
- Support random-access reads and partial updates without re-encrypting an entire large file.
- Maintain a versioned workspace format with strict bounds and fail-closed parsing.
- Provide transaction semantics with an explicit, testable durable-commit point.
- Recover committed transactions after process termination and supported crash/restart scenarios.
- Detect tampering, truncation, reordering, stale references, malformed metadata, and inconsistent generations.
- Prevent nonce reuse under concurrency, process restart, interrupted writes, snapshot restore, and supported key lifecycle operations.
- Bound memory, allocations, journal growth, record sizes, concurrency, retries, and recovery work.
- Preserve portable Storage contracts across Windows, Linux, and macOS while documenting platform-specific durability semantics.
- Keep the implementation modular, reviewable, and independent from UI, authorization, and OS-specific enforcement.

## 3. Non-goals for Sprint 01

- GUI, Tauri, CLI, or user-facing workspace workflows.
- Identity, session, policy, broker, or authorization enforcement.
- Complete Development Mode or Execution Mode working-set lifecycle.
- Filesystem drivers or a claim of universal filesystem mediation.
- Portable Package and complete Recovery Key / Recovery File / Trusted Device workflows.
- Multi-writer transactions across processes. The proposed v1 concurrency model is one writer per workspace with consistent readers; see Section 10.
- Compression, content deduplication, or cross-workspace block sharing.
- Secure physical erasure of old ciphertext or temporary plaintext.
- Protection against a compromised kernel, privileged administrator, hypervisor, or a malicious process already authorized to read plaintext.
- A claim of anti-rollback protection without a trusted monotonic state anchor outside attacker-replaceable Storage.

## 4. Ownership and review model

| Area | Accountable owner | Required collaboration |
|---|---|---|
| Storage architecture, crate boundary, metadata/manifest contracts, public Storage API, versioning, workspace integration | Elman / `@ElmanCod110` | Saleh reviews Crypto boundary; Ali reviews security invariants and failure behavior |
| AEAD API, cryptographic dependency selection, key/nonce lifecycle, authenticated chunk records, chunk encryption/decryption | Saleh / `@ZeroTrace79` | Elman reviews integration/API impact; Ali performs independent security validation |
| Journal and transaction state machine, commit/recovery implementation, corruption handling, concurrency policy, fault-injection framework | Ali / `@alieliteworks-debug` | Elman reviews data model and integration; Saleh reviews cryptographic/nonce interactions |
| End-to-end acceptance and integration | All three | No author self-approval; all security-sensitive changes require two qualified non-author reviews whenever team availability permits |

Ali owns implementation work in the reliability engine. His contribution is not limited to tests or final validation. Saleh owns cryptographic decisions and crypto implementation, not general Storage architecture. Elman owns Storage integration and architecture, not unilateral Crypto or security-validation decisions.

## 5. Crate boundary and dependency direction

The proposed concrete crate is `crates/ark-storage`.

Allowed direct dependencies for the initial Storage crate:

- `ark-core` for stable domain identifiers, version vocabulary, and sanitized shared errors where needed.
- `ark-crypto` for reviewed cryptographic operations and secret-handling primitives.
- Rust standard library for the initial synchronous I/O and data structures.

Do not add a serialization framework, async runtime, logging framework, filesystem abstraction, or platform SDK until its need, feature set, maintenance posture, and security impact have been reviewed.

Dependency direction:

```text
ark-storage ─────► ark-core
      │
      └──────────► ark-crypto

ark-core must not depend on ark-storage or ark-crypto.
ark-storage must not own password authentication, policy, process identity, UI, or OS authorization.
```

The initial implementation should be a modular Rust library. Do not split Storage into processes or extra crates merely to mirror a diagram. Keep the module boundaries internal until separate ownership or dependency isolation is justified.

Candidate module map (not a mandate to create empty modules):

- `format`: versioned header, record framing, format IDs, compatibility checks.
- `codec`: canonical bounded encoding/decoding for persisted metadata.
- `manifest`: workspace generation, namespace entries, file identity, chunk references.
- `chunks`: chunk record read/write and random-access mapping.
- `index`: mapping from logical file generations and chunk coordinates to authenticated records.
- `journal`: journal framing, sequence, transaction records, commit markers.
- `transaction`: transaction lifecycle and durable commit boundary.
- `recovery`: startup inspection, authenticated replay, incomplete-tail handling.
- `integrity`: cross-record consistency and authentication checks.
- `locking`: v1 writer exclusion and reader snapshot coordination.
- `io`: narrow durable I/O abstraction and platform capability contract.
- `error`: Storage-specific error categories mapped to safe shared errors.

## 6. Logical on-disk model

The logical model is independent of the final physical packaging choice. The physical container layout (single file, directory of segments, or another layout), exact field widths, canonical encoding, chunk size, and cryptographic suite identifier must be decided in focused ADRs before the first persistent-format implementation is treated as stable.

A workspace generation consists of:

1. **Workspace envelope** — magic, format version, workspace identity, crypto suite identifier, metadata version, active generation, and bounded locations/lengths for required structures. It contains no plaintext password or raw master key.
2. **Authenticated manifest** — namespace entries and a root generation. It describes directories, file identities, logical names, file lengths, file generations, and references to chunk records.
3. **Encrypted chunk records** — immutable or copy-on-write records containing ciphertext for a bounded plaintext chunk. Each record has enough framing to validate lengths and identify its interpretation before allocating or decrypting.
4. **Authenticated journal** — ordered transaction records and commit markers sufficient to distinguish committed changes from incomplete work and to recover committed state.
5. **Checkpoint/index state** — a derived, authenticated acceleration structure. It must be rebuildable or recoverable from the committed state; it must not become an unauthenticated authority.
6. **Optional snapshot/compaction generation** — a fully written and validated replacement state, published through a recoverable generation switch.

The format must define independent version identifiers for Storage format, metadata schema, and cryptographic suite. Do not overload the application version. Unknown or unsupported versions are rejected; there is no silent crypto downgrade.

## 7. Identity, namespace, and metadata rules

- Every persisted file object has a stable opaque file identity distinct from its current path or display name.
- Directory entries map names to object identities. Rename changes namespace metadata; it must not implicitly change file identity or cryptographic identity.
- Caller-controlled paths and filenames are not authorization identities. Authorization is a future Broker/Policy responsibility and must not be added to Storage as an implicit path allowlist.
- Canonical encoding is required for every field that is authenticated or participates in a record identifier. Duplicate fields, ambiguous integer encodings, unknown critical flags, and trailing data are rejected.
- All length fields, counts, nesting, names, records, chunks per file, files per manifest, and total manifest sizes have explicit upper bounds checked before allocation.
- Metadata needed to interpret ciphertext is authenticated. The parser must not trust a length, version, file identity, generation, or record pointer merely because it appears in a header.
- Storage does not serialize passwords, raw workspace master keys, raw package keys, or recovery secrets.
- Metadata encoding must be deterministic and portable; do not rely on platform-native struct layout, endianness, or filesystem path serialization.

## 8. Cryptographic integration and chunk records

The current merged `ark-crypto` crate provides KDF functionality. It is not yet a complete Storage encryption engine. Sprint 01 therefore has an explicit Crypto prerequisite: the Crypto owner must design and review the production AEAD interface, key-context contract, record authentication behavior, and nonce lifecycle before Storage writes persistent encrypted records.

Storage must not implement an algorithm, nonce scheme, key derivation, or custom streaming protocol on its own.

The chunk record must authenticate, at minimum, the canonical interpretation context required to prevent substitution across workspaces, files, generations, chunk positions, or format versions. The final AAD field set is a Crypto-owner decision reviewed by Storage and Security owners.

Requirements:

- Use a reviewed, maintained upstream AEAD implementation and the agreed primitive family. Record exact crate version/features and rationale.
- Keys are supplied through a narrow reviewed Crypto/key-lifecycle boundary. Storage must not derive keys directly from passwords or persist raw keys.
- Use separated key contexts for data, metadata, journal, and any other distinct cryptographic purpose as approved by the key hierarchy. Do not reuse one key-purpose label across unrelated record types.
- Nonces must be unique for every encryption under the same key. The design must account for concurrency, retries, crash/restart, rollback, restore, cloning, and key rotation.
- Nonce reservation must not be rolled back or reused after an interrupted write. If uniqueness cannot be demonstrated, fail closed and require a safe new key/epoch rather than attempting an unsafe retry.
- Record framing must reject malformed, oversized, truncated, reordered, or unsupported records before dangerous allocation or plaintext release.
- Plaintext is returned only after complete authentication and structural validation. Partial unauthenticated plaintext must never reach callers.
- Cryptographic test vectors must be independently sourced. Round trips alone are insufficient.
- Compression and deduplication are excluded from v1 unless separately threat-modeled and approved.

Chunk size is deliberately OPEN. Benchmark candidate sizes against small-file edits, save bursts, random reads, large sequential reads, and memory pressure before choosing the default.

## 9. Chunk index and partial updates

The index maps a logical file identity and file generation to ordered chunk references. A reference must identify the exact immutable record/generation expected by the authenticated manifest.

The update path must handle:

- reads within a chunk and across chunk boundaries;
- writes within a chunk and across chunk boundaries;
- partial overwrite without re-encrypting unrelated chunks;
- file extension and truncation;
- empty files and zero-length operations;
- rename and delete through namespace-generation updates;
- stale references and concurrent readers;
- large offsets and integer overflow;
- abandoned/orphaned records after uncommitted transactions.

Prefer immutable/copy-on-write chunk records for updates. Reclamation of unreachable old records belongs to a reviewed compaction procedure, not an opportunistic in-place overwrite.

## 10. Transaction, journal, and durability contract

A successful write operation must have an explicit meaning. The proposed durable-commit contract is:

> Once Storage returns a durable-commit success, the transaction's authenticated data records and commit decision have crossed the documented platform durability boundary. A supported restart or crash-recovery operation must either expose the complete committed generation or fail closed; it must not expose a mixed or unauthenticated state.

The journal must contain authenticated, sequence-bound records sufficient to determine transaction ordering and to replay every committed operation. A commit record must reference a transaction whose required data and metadata records have already crossed the required durability boundary, or the journal must contain sufficient authenticated redo data to reconstruct them.

Candidate transaction flow (exact record ordering and flush barriers must be validated and accepted before implementation):

1. Validate the request, bounds, workspace generation, and writer lease.
2. Produce new immutable encrypted chunk/metadata records using the approved Crypto API and a never-reused nonce.
3. Append the transaction's authenticated redo information and references to the journal.
4. Flush all data required by that transaction according to the agreed durable I/O contract.
5. Append the authenticated commit decision and flush it.
6. Only then acknowledge durable commit to the caller.
7. Update/checkpoint the manifest and index through a recoverable generation publication. A crash before checkpoint must still be recoverable from committed journal state.

The implementation must distinguish write completion, data flush, journal flush, commit acknowledgement, and checkpoint publication. A close event, debounce timer, UI action, or shutdown callback is not a durability guarantee.

The platform I/O layer must document what its flush primitive promises on each supported filesystem/OS and what it cannot promise about controller caches or lying hardware. Unsupported durability behavior must be explicit, not silently reported as durable.

## 11. Recovery and corruption behavior

Recovery runs before the workspace is made available for normal operations.

Proposed recovery sequence:

1. Acquire exclusive recovery/writer ownership.
2. Parse the bounded envelope and validate format and crypto-suite support.
3. Authenticate the manifest/checkpoint and inspect journal framing.
4. Scan records in bounded sequence order; validate lengths, sequence/generation relationships, authentication, and transaction transitions.
5. Determine the last complete committed transaction.
6. Replay committed operations idempotently; discard or leave unreachable data from incomplete uncommitted transactions according to the accepted format.
7. Validate the resulting manifest/index and all required references before publishing the recovered generation.
8. Persist the recovery checkpoint only after the resulting state is fully validated and durable.
9. Release recovery ownership and expose the store only after all checks pass.

Failure classification:

- **Incomplete final tail:** may be ignored or truncated only when the format proves it is an incomplete terminal append after the last valid committed record and no committed state is discarded.
- **Authentication failure, invalid complete record, sequence gap, generation conflict, invalid pointer, or corruption before the terminal tail:** fail closed. Do not silently skip records or return data from an uncertain generation.
- **Unknown version or unsupported crypto suite:** reject without fallback or downgrade.
- **Insufficient resource budget:** stop safely with a bounded error; do not partially publish recovered data.

Recovery must be idempotent. Running it twice after a successful recovery must yield the same committed logical state. Any quarantine or repair action must preserve the original evidence where practical and must never label unauthenticated data as recovered successfully.

## 12. Snapshot, checkpoint, and compaction

Checkpointing creates a new authenticated representation of the current committed generation. Compaction may reclaim unreachable records only after a newer complete generation has been written, flushed, validated, and safely published.

Publication must use a platform-supported atomic/recoverable mechanism. Where replacement/rename requires a parent-directory flush, the adapter must perform and test it. If atomic publication semantics are unavailable or uncertain, retain the previous valid generation and journal rather than deleting the only recoverable copy.

Snapshots used by readers must pin a consistent generation. A reader must not observe a manifest from one generation with chunk references from another.

## 13. Concurrency policy

Proposed v1 model:

- One active writer per workspace.
- Multiple readers may read a pinned immutable snapshot/generation.
- A transaction publishes a new generation; readers already pinned to an earlier generation may finish consistently.
- A second writer must receive a bounded, typed busy/lock error or wait only through an explicitly bounded policy.
- Lock ownership must not rely solely on a PID or process name. Stale-lock recovery requires platform-appropriate evidence and a safe protocol.
- Cross-process locking and process-crash behavior require implementation and tests on Windows, Linux, and macOS.
- Multi-writer concurrency, merge semantics, and distributed locking are deferred.

This is a proposed scope control for the first implementation, not a claim that the current repository already enforces it.

## 14. Error handling and diagnostics

Storage errors must distinguish, without leaking secrets:

- invalid request / bounds;
- unsupported format or crypto suite;
- authentication or integrity failure;
- malformed or truncated data;
- transaction conflict or lock contention;
- durability/flush failure;
- recovery required / recovery failed;
- resource limit;
- I/O failure.

Do not include plaintext, password, key material, nonce secrets, recovery material, or decrypted metadata in logs, panic messages, Debug output, telemetry, or user-visible errors. Do not use panic/unwrap/expect in production paths; follow workspace lint policy. Preserve low-level diagnostic detail only in a controlled, secret-safe internal error context.

## 15. Resource and parser limits

Every externally sourced or persisted value is untrusted. Define explicit limits for:

- maximum header and metadata bytes;
- maximum manifest bytes and entry count;
- maximum record and chunk lengths;
- maximum number of chunks per file and records per transaction;
- maximum journal scan and replay work;
- maximum nested metadata depth;
- maximum concurrent operations and pending buffers;
- maximum lock wait and I/O retry time;
- maximum recovery time/work budget and compaction temporary space.

Check arithmetic before addition, multiplication, slicing, conversion, or allocation. Allocation failure, integer overflow, and unknown fields must never create a partially trusted state.

## 16. Testing and evidence requirements

Minimum evidence before Storage Foundation acceptance:

- unit tests for format framing, canonical encoding, bounds, generations, manifest validation, and error mapping;
- independent known-answer tests for the selected AEAD interface;
- negative tests for bit flips, tag failures, truncated/reordered/substituted records, unknown versions, oversized lengths, duplicate/ambiguous metadata, stale references, invalid journal transitions, and nonce reuse attempts;
- property tests for chunk-boundary reads/writes, truncate/extend, transaction state transitions, and recovery idempotence;
- API-connected fuzz targets for the actual parser and transaction/recovery entry points;
- deterministic fault injection at every write/flush/commit/checkpoint/publication boundary;
- process-crash and restart tests, plus VM/power-cut simulation where available;
- concurrency tests for reader snapshots, writer exclusion, cancellation, and stale lock handling;
- benchmark workloads for small files, editor save bursts, large sequential reads, random reads, partial updates, journal growth, recovery, and memory usage;
- exact-head CI on Windows, Linux, macOS, and the workspace MSRV.

A passing mock-only test does not prove that the production AEAD, filesystem, or flush primitive works. Record which evidence is unit-level, API-connected, OS-backed, or simulated. Do not claim physical power-loss guarantees from a process-kill test.

## 17. Open decisions and required owners

| Decision | Owner | Required evidence / reviewer |
|---|---|---|
| Physical container layout and segment publication model | Elman | Storage and Ali review; crash matrix |
| Canonical metadata codec and strict version behavior | Elman | bounded parser tests; Ali review |
| Exact storage header and manifest schema | Elman | format ADR; Saleh and Ali review |
| AEAD crate/version/features and production API | Saleh | independent KATs, dependency review; Ali and Elman review |
| Key-context / purpose separation for data, metadata, and journal | Saleh | alignment with accepted key hierarchy; Elman and Ali review |
| Nonce reservation, restart, restore, clone, and key-epoch behavior | Saleh | crash/fault tests; Ali independent review |
| Exact authenticated associated-data fields | Saleh | Storage substitution tests; Elman and Ali review |
| Transaction record layout and commit ordering | Ali | durability/fault-injection matrix; Elman and Saleh review |
| Torn-tail vs corruption policy | Ali | adversarial corpus and recovery idempotence |
| v1 locking and stale-lock behavior | Ali | OS-backed multi-platform tests; Elman review |
| Flush semantics and supported filesystem claims | Elman | platform evidence; Ali review |
| Chunk size and index strategy | Elman + Saleh | benchmark results and memory bounds |
| Anti-rollback anchor | Deferred to trusted external state design | No anti-rollback claim in local-only v1 |

Do not silently close an open decision by selecting a convenient implementation default. Record a decision, rationale, threat impact, compatibility impact, owner approval, and migration implications.

## 18. Definition of Storage Foundation completion

The foundation is ready for downstream Runtime/Filesystem integration only when:

- the Storage format and Crypto/nonce contracts have explicit owner approval;
- the crate boundary and public APIs are reviewed and documented;
- committed writes have a tested, platform-qualified durability meaning;
- recovery is idempotent and fault-injection evidence covers commit boundaries;
- invalid/tampered data is rejected before plaintext publication;
- nonce uniqueness is justified across all supported lifecycle events;
- concurrency and lock semantics are documented and tested;
- resource bounds and parser/fuzz tests are in place;
- exact-head CI and independent security review are complete;
- residual limitations and unsupported platform/filesystem combinations are explicit.

This completion gate does not certify the full ARK product, filesystem mediation, working-set cleanup, package/recovery flows, or production readiness.
