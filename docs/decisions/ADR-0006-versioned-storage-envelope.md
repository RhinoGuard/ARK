# ADR-0006: Versioned Storage Envelope and Physical Layout

- **Status:** Proposed — not binding; requires explicit approval from Storage, Crypto, and Security owners.
- **Date:** 2026-12-15
- **Decision scope:** ST-02 / Issue #72; versioned workspace envelope, physical container layout, and safe generation publication.
- **Accountable owner:** ElmanCod110 — Storage architecture and integration.
- **Required reviewers:** ZeroTrace79 — cryptographic interpretation and key/nonce implications; alieliteworks-debug — threat model, parser, crash/recovery, and reliability implications.
- **Prerequisite:** ST-01 / Issue #71 is merged via PR #122.
- **Related work:** ST-06 / #76 (AEAD/key context), ST-13 / #83 (journal), ST-23 / #93 (durable I/O), ST-13.1 / #100 (journal schema), ST-13.2 / #101 (transaction state machine), ST-13.3 / #102 (cross-owner review).

> This is a reviewable proposal, not an accepted persistent-format contract. No implementation may treat the proposed field layout, physical layout, or generation semantics as frozen until the required owners approve the ADR and dependent contracts are reconciled.

## 1. Context and problem

ARK needs a stable way to identify and interpret a workspace before it can safely parse manifests, indexes, chunk records, or journal data. The existing Storage architecture and design documents establish the logical elements, but intentionally leave the binary field layout, physical packaging, canonical encoding, exact bounds, and publication protocol open.

The envelope is security-critical. It influences parser behavior, version selection, cryptographic context, generation selection, and recovery. Ambiguous or unauthenticated interpretation metadata can cause downgrade, substitution, truncation, cross-workspace confusion, or mixed-generation reads.

This ADR narrows the design for owner review. It does not select an AEAD implementation, define final AAD bytes, allocate nonces, define the WAL record schema, or claim platform durability.

## 2. Requirements and invariants

The format must preserve at least these requirements:

- **Independent version domains:** Storage format version, metadata schema version, and crypto-suite identifier are distinct. Application version is not a storage-format selector.
- **Workspace binding:** Every workspace container is bound to a stable opaque workspace identity.
- **Generation clarity:** Workspace/manifest generation, logical file generation, and immutable physical record generation are distinct concepts and must never be conflated.
- **Canonical interpretation:** Authenticated fields have one canonical encoding. Ambiguous integer encodings, duplicate fields, unknown critical flags, invalid reserved values, and trailing bytes are rejected.
- **Bounded parsing:** Every length, count, offset, nesting level, record size, and aggregate allocation has an explicit upper bound checked before allocation or I/O based on untrusted values.
- **No credential persistence:** Passwords, raw master keys, raw data keys, and recovery secrets are never serialized in the envelope or manifest.
- **Authenticated interpretation:** Every field that changes how persisted bytes are interpreted is authenticated by the approved cryptographic design. The exact authentication construction and AAD encoding remain owned by ST-06 / #76.
- **No silent downgrade:** Unsupported versions and suites are rejected. There is no fallback to a weaker or older crypto suite.
- **Consistent publication:** Readers observe one complete committed generation, never a mixture of envelope, manifest, and record generations.
- **Honest rollback scope:** AEAD authenticity does not itself prevent replacement with an older valid workspace image. No anti-rollback guarantee is claimed without an external trusted generation anchor.

Relevant baseline invariants: ARK-SEC-013 through ARK-SEC-020, ARK-SEC-021 through ARK-SEC-025, ARK-SEC-027, ARK-SEC-030, and ARK-SEC-031.

## 3. Proposed logical envelope

The envelope is a small, bounded bootstrap structure. Its job is to identify the format and locate the authenticated root state; it must not become an unauthenticated authority for interpreting workspace content.

### 3.1 Candidate fields

The following semantic fields are proposed. Their exact byte widths, ordering, endianness, and canonical encoding are intentionally **OPEN** until reviewed and specified in the format schema.

| Field | Purpose | Status |
|---|---|---|
| Magic | Identify an ARK Storage container and reject unrelated input early | Required; exact bytes OPEN |
| Envelope/header length | Bound the bootstrap parser and locate the following region | Required; width and maximum OPEN |
| Storage format version | Select the physical framing and envelope rules | Required; encoding OPEN |
| Metadata schema version | Select manifest/metadata interpretation independently | Required; encoding OPEN |
| Crypto suite ID | Select only a fixed, locally supported reviewed suite | Required; registry and value OPEN |
| Critical feature flags | Declare interpretation-critical format features | Proposed; bit assignments OPEN |
| Workspace ID | Bind the container to one workspace identity | Required; wire encoding OPEN |
| Active manifest generation | Identify the candidate committed root generation | Required; relationship to journal/checkpoint OPEN |
| Root/manifest locator | Locate the authenticated root metadata in the selected physical layout | Required; representation depends on layout |
| Header authentication reference | Bind interpretation-critical header values to the approved cryptographic context | Required conceptually; construction owned by #76 |

No raw key, password, password-derived key, recovery secret, or secret-bearing debug field belongs in this structure.

### 3.2 Bootstrap trust rules

The envelope is an untrusted discovery hint until the selected root has been authenticated. Before authentication, the parser may use only fixed/minimum bounded bootstrap framing and a locally enforced maximum header size. It must not expose workspace contents, allocate from unchecked lengths, follow arbitrary offsets, or treat any parsed generation, suite, flag, or locator as authoritative.

The root locator is a bounded lookup hint only. It identifies a candidate root descriptor; it does not establish that the candidate is current, committed, or authentic. The authenticated root descriptor/manifest must independently bind and validate at least:
- workspace identity;
- Storage format version and metadata schema version;
- locally allowlisted crypto-suite identifier;
- interpretation-critical flags;
- candidate manifest/root identity and generation;
- the root's parent/target relationship where the transaction protocol requires it;
- the key epoch required to authenticate each referenced immutable record.

The candidate envelope and authenticated root descriptor must agree on every duplicated interpretation-critical value. Any mismatch, unsupported selector, unknown critical flag, missing historical key, or invalid generation/reference relationship fails closed. There is no fallback to another suite, version, root, or key epoch.

This establishes authenticity of the selected candidate, not freshness. An older complete authenticated workspace image may still be replayed unless a separate trusted anti-rollback anchor is introduced; this ADR makes no such guarantee.

The exact serialized root descriptor and authentication bytes, including the final AAD field order and widths, remain owned by #76 and the accepted physical schema. This ADR does not prescribe a custom MAC or encryption construction.

## 4. Generation model

The format must use separate names and semantics for these identifiers:

1. **Workspace generation:** identifies a published logical workspace state.
2. **Manifest generation:** identifies one authenticated namespace/index root. Whether this is identical to workspace generation or a separately versioned object remains OPEN.
3. **File generation:** identifies the logical revision of a file object. A partial file update may create a new file generation while reusing unchanged immutable chunk records.
4. **Record generation:** identifies the immutable physical generation of a chunk/record. It is not rewritten merely because the logical file changes elsewhere.

A manifest entry must bind each chunk reference to the exact immutable Record Generation, chunk coordinate, and expected key_epoch it requires. A reader resolves the record through the pinned authenticated manifest/root descriptor and authenticates it using that reference's historical key epoch; it must not infer the record generation or key epoch from the latest File Generation or current workspace epoch. Missing historical key material or any epoch/reference mismatch fails closed.

A record that is no longer reachable from the authenticated committed manifest/index is not a valid current file record merely because its authentication tag is valid. Old but valid ciphertext may be retained for recovery/compaction purposes, but it must not be accepted as a current reference unless an authenticated committed root explicitly references it.

The exact serialized fields and AAD binding for these identities are owned jointly by #76, #100, and #102. This section records the required semantic distinction; it does not freeze their binary encoding.

## 5. Physical layout alternatives

Three candidate layouts were considered:

### Option A — One monolithic container file

All envelope, manifests, records, and journal data live in one file.

**Advantages**
- Simple external workspace representation and fewer filesystem objects.
- One top-level object to move or copy.
- Potentially straightforward workspace discovery.

**Costs and risks**
- Safe updates and compaction require careful append/copy-on-write or dual-root design.
- Replacing a large container can be expensive.
- A torn root update or incorrect flush ordering can make recovery difficult.
- Concurrent readers and writers need explicit snapshot and file-replacement semantics.

### Option B — Directory-backed container with immutable record segments

A workspace is represented by a dedicated directory containing a small envelope/root descriptor, immutable data segments, journal segments, and authenticated manifest/checkpoint generations.

**Advantages**
- Copy-on-write records and generation staging can avoid in-place mutation of committed records.
- New immutable segments can be written and validated before publishing a new root.
- Compaction can create a new generation while retaining the previous valid generation until publication is complete.
- Large data files need not be rewritten merely to update a small amount of metadata.

**Costs and risks**
- More filesystem objects and directory operations.
- Rename, replacement, directory enumeration, and parent-directory durability vary by platform/filesystem.
- Cleanup and orphan handling require strict generation reachability rules.
- A directory copy taken during publication may be inconsistent unless snapshot/export semantics are defined.

### Option C — Hybrid container

A small root/envelope file selects immutable segment files in a sibling data directory.

**Advantages**
- Keeps root discovery small while retaining immutable data segments.
- Allows root publication to be a narrow operation after new segments are ready.

**Costs and risks**
- Introduces a two-object namespace and more complicated move/rename semantics.
- Root and segment directory durability must be coordinated.
- Recovery must handle missing, stale, or orphaned segment references.

### 5.1 Provisional direction for review

**Option B (directory-backed, immutable/copy-on-write segments) remains a provisional preference only**, because it aligns with immutable record generations, staged publication, partial updates, and later compaction without requiring whole-container rewrites. It is not a frozen physical-format decision and must not be implemented as a persistent contract yet.

Approval depends on:
- platform-specific durable write/replace/rename, locking, and parent-directory semantics from #93;
- a concrete crash matrix and recovery behavior from #83/#84;
- crypto context, per-reference key_epoch, and nonce lifecycle compatibility from #76/#78;
- evidence that supported Windows, Linux, and macOS filesystem operations can preserve the required publication invariant under the documented failure model.

The unresolved namespace/durability behavior is a blocker, not an implementation detail. If Option B cannot satisfy the contract on a supported platform, the team must revisit Options A or C rather than silently weakening the commit contract.

## 6. Proposed publication protocol

The following is a logical ordering, not a platform-independent durability claim:

1. Create a new unpublished generation in a staging namespace.
2. Write all new immutable data/metadata segments using bounded, canonical framing.
3. Authenticate and validate the new manifest/root and every required reference.
4. Execute the accepted `DataFlushBarrier` for all data/metadata referenced by the transaction.
5. Append the journal commit record and execute the accepted `JournalFlushBarrier`.
6. **Only after `JournalFlushBarrier` succeeds may Storage acknowledge the transaction as durably committed to its caller.** A failed or ambiguous commit append/flush is `CommitOutcomeUnknown`, not an abort; writes remain blocked until recovery resolves it.
7. Publish the matching manifest/index root through the accepted atomic/recoverable replacement operation.
8. Flush the containing directory or equivalent namespace metadata where the platform contract requires it, then append and durably flush the matching checkpoint marker.
9. Retain the previous valid generation until snapshot/recovery-retention rules and the accepted reclamation policy permit deletion. A checkpoint/reclamation authorization is distinct from the caller's durable-commit acknowledgement.

The final transaction order, journal commit record, flush barriers, rename behavior, and error mapping are owned by #83/#84/#101 and #93. This ADR does not claim that a filesystem rename or directory operation is durable on every platform. The logical distinction is: `JournalFlushBarrier` establishes durable transaction commit; root publication plus durable checkpoint marker establishes checkpoint/reclamation progress. The latter must never be used to retroactively redefine the former.

Recovery must distinguish at least these outcomes:
- **Proven pre-commit abort:** no durable commit decision exists; the prior committed root remains authoritative and the incomplete transaction may be safely discarded according to the journal contract.
- **Indeterminate commit:** the commit append/flush result cannot establish whether a durable commit decision exists. The store remains unavailable for new writes until recovery resolves the journal; it must not report abort or success by guess.
- **Durable commit, publication/checkpoint pending:** `JournalFlushBarrier` established the commit decision, so the transaction may already have been acknowledged as durable. The matching root/checkpoint is not yet complete; checkpointing and reclamation remain blocked, and recovery must replay/reconcile the durable transaction before writes resume under the state-machine contract.
- **Published/checkpointed commit:** the matching authenticated root and checkpoint marker are durable. This permits checkpoint progress, subject to independent snapshot and recovery-retention checks; it is not the point at which the transaction first becomes durably committed.

A failure after a durable journal commit is not equivalent to a pre-commit failure. The implementation must preserve the evidence needed for recovery and must never reopen for writes while a durable transaction remains unresolved.

## 7. Version and compatibility policy

- Storage format, metadata schema, and crypto suite have independent identifiers and independent compatibility rules.
- The application version is informational only and must not silently reinterpret persisted data.
- Unknown Storage versions, unknown metadata schemas, and unsupported crypto suites are rejected before normal access.
- Unknown critical flags are rejected. Unknown non-critical flags may be ignored only if the final schema explicitly defines that behavior and proves they cannot change security interpretation.
- No silent crypto downgrade or fallback is allowed.
- Migration is staged: write a new representation, authenticate and validate it, durably publish it, and preserve the previous valid representation until the new one is recoverable.
- An interrupted migration must resume safely or leave the previous generation usable. It must never destroy the only known-good copy.
- Compatibility claims require a tested matrix across application, Storage format, metadata schema, and crypto suite versions.

The exact compatibility matrix, version widths, reserved ranges, and migration trigger rules remain OPEN for review.

## 8. Parser and resource limits

The final format schema must specify numeric maxima for at least:
- envelope/header length;
- manifest and metadata length;
- segment and record length;
- file count and directory-entry count;
- chunk count per file and total chunk references;
- filename/path component length and nesting depth;
- journal record length and scan/replay budget;
- offset arithmetic and total workspace metadata budget.

All arithmetic must use checked operations. Bounds are enforced before allocation, slicing, seeking, or cryptographic processing. The parser rejects integer overflow, overlapping/ambiguous regions, out-of-range references, duplicate critical fields, non-canonical encodings, and trailing garbage unless a future version explicitly defines an extension region.

Numeric values are deliberately not invented in this ADR. They must be selected from threat-model budgets and workload evidence, then frozen in the schema before parser implementation.

## 9. Security and recovery consequences

If accepted, the proposed direction would:
- give the parser a versioned, bounded bootstrap contract;
- keep Storage, metadata, and crypto-suite versioning independent;
- prevent logical file revisions from being confused with immutable ciphertext record identity;
- support staged publication and copy-on-write updates;
- make unknown versions and unsupported crypto suites fail closed.

It would not, by itself:
- provide AEAD, nonce uniqueness, key separation, or key rotation;
- provide WAL transaction semantics or crash recovery;
- provide physical power-loss guarantees on every filesystem/device;
- prevent rollback to an older complete authenticated workspace image;
- securely erase obsolete ciphertext or plaintext;
- prove that directory operations are atomic or durable on every supported platform.

These remain separate owner-reviewed contracts and implementation/test obligations.

## 10. Required owner decisions before acceptance

### Storage — Elman
- Confirm workspace/manifest/file/record generation semantics and the physical layout recommendation.
- Specify exact canonical field order, encoding, and numeric bounds after cross-owner review.
- Confirm the root locator and namespace model integrate with the Storage API and future WAL.

### Crypto — Saleh
- Confirm the crypto-suite identifier model and its binding to authenticated header/manifest context.
- Define which envelope/header fields must be included in AAD and how the header itself is authenticated.
- Confirm that the generation distinctions are sufficient for key/nonce context and do not permit record substitution or unsafe replay.
- Identify any conflict with the approved key hierarchy or future key-epoch lifecycle.

### Security Validation / Reliability — Ali
- Review parser trust transitions, resource bounds, unknown-field/version behavior, and fail-closed cases.
- Review Options A/B/C and the proposed publication sequence against crash, torn-write, disk-full, rename, and recovery scenarios.
- Identify required negative tests and fault-injection points, including old but valid unreferenced records and mixed-generation references.

### Cross-owner gate
Acceptance requires explicit non-author approvals from Saleh and Ali on the exact PR head. Any unresolved objection must remain an OPEN item; an approval must not be inferred from silence, a review request, or an earlier architecture review.

## 11. Decision status and open questions

### Semantically established by reviewed contracts (not byte-level format approval)
- Storage format version, metadata schema version, and crypto-suite selector are independent domains.
- Unsupported versions/suites and unknown critical flags fail closed; no silent crypto fallback is allowed.
- The envelope locator is an untrusted bounded lookup hint, not an authority for root identity or freshness.
- Authenticated root/manifest state must bind workspace identity, version domains, critical flags, root generation and relevant parent/target transaction relationship.
- Each immutable record reference carries its expected Record Generation and key_epoch; reads use the pinned authenticated reference and the corresponding historical key.
- A durable journal commit awaiting root publication is distinct from a proven abort and from an indeterminate commit. Recovery must resolve it before writes resume.
- No anti-rollback guarantee is claimed without an external trusted anchor.

These semantic constraints are not authorization to choose byte widths, numeric registry values, or a physical layout.

### Open questions — intentionally not frozen

1. Exact magic bytes, field widths, byte order, canonical encoding, and header length limit.
2. Exact Storage format and metadata schema version encoding and initial values.
3. Crypto-suite registry values and version/algorithm deprecation policy.
4. Exact header/root authentication construction and final AAD fields, widths, and canonical encoding (#76).
5. Whether workspace and manifest generation are one identifier or two, and exact parent/target generation constraints.
6. Exact root descriptor schema, authenticated root identity, manifest locator, and segment naming/identity scheme.
7. Final physical layout after #93 platform durability and namespace evidence.
8. Numeric parser/resource limits based on threat-model budgets, supported workloads, and benchmarks; no arbitrary numeric ceilings are selected here.
9. Whether an external anti-rollback anchor will be supported; absent one, rollback to an older complete authenticated image remains possible.
10. Clone/restore execution contract: define the explicit read-only restored state, the transition that can enable writes, and how that transition proves fresh independent write-key material plus durable nonce-reservation state and cross-process writer fencing are established before any write-capable API is exposed (#76/#78/#93). The policy statement alone is not an implementation mechanism; until the mechanism and crash/fork/restore tests exist, restored clones must remain read-only.
11. Migration compatibility matrix and whether any in-place upgrade path is permitted.

## 12. Implementation gate

This ADR is documentation-only and **does not authorize persistent-format implementation**.

Before persistent bytes are treated as stable:
- this ADR must be accepted by the required owners;
- ST-06 / #76 must define and review the Crypto/AAD/key-context contract;
- ST-23 / #93 must define the platform durable-I/O contract;
- ST-13 schema/state-machine work (#100/#101) must reconcile generation and publication semantics;
- ST-13.3 / #102 must record the cross-owner review outcomes.

A draft, mock, passing compile, or successful happy-path test does not satisfy these gates.

## 13. References

- [ST-02 — Issue #72](https://github.com/RhinoGuard/ARK/issues/72)
- [ST-01 — Issue #71](https://github.com/RhinoGuard/ARK/issues/71) and [PR #122](https://github.com/RhinoGuard/ARK/pull/122)
- [Storage Architecture](../storage/STORAGE_ARCHITECTURE.md)
- [Storage Design](../storage/STORAGE_DESIGN.md)
- [Storage and Recovery](../storage/STORAGE_AND_RECOVERY.md)
- [Versioning and Migration Policy](../architecture/VERSIONING_AND_MIGRATION.md)
- [Cryptography Design](../cryptography/CRYPTOGRAPHY.md)
- [Security Invariants](../architecture/SECURITY_INVARIANTS.md)
- [ST-06 / #76](https://github.com/RhinoGuard/ARK/issues/76), [ST-13 / #83](https://github.com/RhinoGuard/ARK/issues/83), [ST-23 / #93](https://github.com/RhinoGuard/ARK/issues/93), [#100](https://github.com/RhinoGuard/ARK/issues/100), [#101](https://github.com/RhinoGuard/ARK/issues/101), and [#102](https://github.com/RhinoGuard/ARK/issues/102).
