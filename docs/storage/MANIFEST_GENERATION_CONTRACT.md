# Manifest and Generation Consistency Contract

- **Status:** PROPOSED — owner-review baseline; not a frozen persistent-format or wire contract.
- **Scope:** Storage manifest references, logical generations, immutable record identity, snapshot consistency, and journal/recovery integration.
- **Accountable owner:** ElmanCod110 — Storage architecture and metadata/manifest contract.
- **Required reviewers:** ZeroTrace79 — cryptographic AAD/key-epoch and nonce implications; alieliteworks-debug — journal, recovery, parser, and adversarial consistency validation.
- **Related work:** ADR-0006, ADR-0007, ST-06 / #76, ST-08 / #78, ST-13 / #83, #100, #101, and #102.

> This document defines semantic invariants only. It does not freeze byte layouts, field widths, canonical encoding, numeric bounds, cryptographic constructions, nonce allocation, or platform durability primitives. Those remain owned by the relevant contracts and must be reconciled before persistent-format implementation.

## 1. Purpose

Storage must distinguish the logical state of a workspace, the authenticated manifest that describes that state, a file's logical revision, and the immutable physical record containing encrypted bytes.

Conflating these identities creates several failure modes:
- unchanged ciphertext becomes unreadable after an unrelated partial file update;
- a valid old record can be substituted for a newer record;
- a manifest can reference chunks from mixed file or workspace generations;
- recovery can publish a state different from the transaction that was committed;
- an authenticated but unreachable record can be mistaken for current file content.

The manifest is the authenticated authority for the current namespace and the exact records reachable from a committed workspace state. A record's authentication tag alone does not make it current.

## 2. Identity and generation vocabulary

These identifiers have distinct semantics and must use distinct domain types in implementation, even if a future encoding gives them the same integer width.

| Identity | Meaning | Changes when |
|---|---|---|
| `WorkspaceId` | Stable identity of one workspace lineage | A supported clone/fork creates a new workspace identity |
| `WorkspaceGeneration` | Logical committed state number of the workspace | A new workspace transaction is committed |
| `ManifestGeneration` | Identity/order of an authenticated namespace and chunk-map root | A new manifest root is published |
| `FileId` | Stable identity of a logical file object, independent of path | Never on rename or content update; a newly created file receives a new identity |
| `FileGeneration` | Logical revision of one file's content/metadata state | That file's logical content or generation-relevant metadata changes |
| `RecordId` | Identity of one immutable physical record object | A new physical record is created |
| `RecordGeneration` | Immutable generation/version identity of that physical record | A new immutable record instance is created; it is never rewritten in place |
| `TransactionId` | Identity of one transaction attempt | A new transaction begins |
| `JournalSequence` | Strict order of journal records in the journal stream | Each journal record is appended |

Workspace and manifest generations are deliberately separate semantic concepts. Whether v1 maps them one-to-one, or permits more than one manifest revision within a workspace generation, remains an explicit design decision for #83/#101 and the final format schema. Implementations must not silently equate them or overload one field to mean both.

Generation counters must never wrap. Exhaustion is a typed fail-closed condition requiring a separately reviewed migration/re-key strategy. A counter value is not a trusted anti-rollback anchor merely because it is authenticated.

## 3. Manifest authority and reachability

A successfully authenticated and committed manifest is the sole authority for the current logical namespace and current chunk references.

For every file entry, the manifest must bind:
- the stable `FileId`;
- the current logical `FileGeneration`;
- the file length and logical chunk layout;
- each chunk coordinate to the exact `RecordId` and immutable `RecordGeneration` expected at that coordinate;
- the expected plaintext length or other bounded structural metadata required to validate the chunk.

A reader must resolve a chunk through the authenticated manifest reference. It must not select a record by scanning for the newest-looking generation, by trusting a physical filename, or by accepting whichever record has a valid AEAD tag.

A record is current only if it is reachable through the authenticated committed manifest/index selected by the accepted root/checkpoint protocol. A complete, authentic record that is not referenced by the selected committed root is an orphan or retained historical object, not current file content.

Historical records may be retained for recovery, snapshots, or deferred compaction. Their presence does not authorize exposing them as current state. Reclamation is permitted only after the accepted checkpoint, snapshot-pinning, and recovery-retention rules prove they are no longer needed.

## 4. Partial-update and immutable-record rule

A partial file update creates a new logical `FileGeneration`. It creates new immutable records only for chunks whose plaintext or authenticated interpretation context changes.

Unchanged chunks may be reused without re-encryption:
1. Read the prior authenticated manifest entry.
2. Validate the existing chunk reference and record identity.
3. Carry the exact `RecordId` and `RecordGeneration` reference into the candidate manifest for each unchanged chunk.
4. Create new immutable records with fresh record identities and approved fresh nonces for changed chunks.
5. Bind the new `FileGeneration` and complete chunk map in the candidate manifest.
6. Publish the candidate manifest only through the accepted transaction and durable-publication protocol.

The data-chunk cryptographic context must bind the immutable record identity and chunk coordinate, together with the workspace/file identity and approved format/version context. It must not depend on a mutable logical `FileGeneration` if unchanged ciphertext is to remain reusable across file generations.

The authenticated manifest supplies the missing logical binding: it binds the new `FileGeneration` and chunk coordinate to the exact immutable record identity/generation. Therefore a chunk from an older file revision is reusable only when the newly committed manifest explicitly references that exact record at that exact coordinate.

This rule is semantic. The exact AAD fields and encoding are owned by #76 and must be agreed with the journal schema in #100.

## 5. Rename, delete, and namespace-only changes

A rename changes the authenticated namespace mapping but does not, by itself, change `FileId`, file content, or `FileGeneration`. It requires a new candidate manifest/root and a transaction that publishes the namespace change.

A delete removes the file from the new manifest's reachable namespace. It does not immediately authorize physical deletion of its records: old snapshots, readers, recovery, or checkpoints may still require them.

A create allocates a new `FileId` and an initial `FileGeneration`. Reusing an old `FileId` after deletion is forbidden within the same workspace lineage unless a separately reviewed identity-reuse protocol is defined; v1 should not reuse it.

Path strings are names, not object identities. Case-folding, normalization, separator rules, and canonical path encoding belong to the metadata codec contract and must not be inferred by the generation model.

## 6. Workspace publication and snapshot consistency

A candidate transaction operates against one explicit parent committed state. Its journal and manifest references must agree on:
- parent and target workspace generation;
- parent and target manifest generation;
- transaction identity;
- the exact file generations changed by the transaction;
- the exact immutable record identities introduced or reused.

A transaction must not publish a manifest derived from a stale parent generation. If the active committed parent changed, the transaction must fail with a typed conflict or be rebuilt against the new parent; it must not merge implicitly.

Readers pin one authenticated committed manifest/root for the lifetime of a read snapshot. Every file entry and chunk reference used by that reader must resolve through that pinned root. A reader must never combine a manifest from one generation with records selected from another generation by a global "latest" lookup.

The physical root publication and durable acknowledgement sequence is owned by #83/#101 and #93. This document does not claim that a successful write, rename, or file flush alone publishes a committed workspace generation.

## 7. Journal and recovery linkage

Every journal operation that changes logical state must identify its transaction and its expected parent/target generation relationship. The journal must be sufficient for recovery to determine whether a complete committed transaction advances the workspace state and which manifest/root it produces.

The following semantic invariants apply:
- `TxBegin` identifies the expected parent committed generation.
- `TxOp` references are scoped to that transaction and use explicit file and record identities; operation ordering is established by the journal sequence and operation index.
- `TxCommit` authenticates the transaction's target generation and the complete operation set.
- A checkpoint/manifest publication identifies the committed transaction and target manifest generation it represents.
- Recovery replays only complete authenticated committed transactions, in the order and under the barriers defined by #83/#101 and #93.
- Replay is idempotent: applying recovery twice must produce the same logical manifest and generation state.
- A missing or torn terminal commit is not committed. If commit bytes may have reached storage but the required synchronization failed, the caller-visible result is indeterminate and recovery must resolve it; it must not be mislabeled as an established abort.
- Recovery must not synthesize a manifest reference to an unverified, unauthenticated, or generation-mismatched record.

Journal AAD must authenticate the key epoch as a distinct semantic value for every journal record, as required by the journal schema review. #76 and #100/#101 must agree on the exact field and canonical representation; a nonce component is not a substitute for an authenticated AAD field.

## 8. Cryptographic context boundaries

The cryptographic contract must preserve these distinctions:

| Record purpose | Required semantic binding |
|---|---|
| Data chunk | Workspace identity, file identity, immutable record identity/generation, chunk coordinate, format/version and purpose context |
| Manifest/metadata | Workspace identity, manifest generation, record identity/generation, metadata purpose and schema/version context |
| Journal record | Workspace identity, transaction identity, workspace/manifest generation context, journal sequence, immutable record identity/generation, key epoch, journal purpose and schema/version context |

The table is not a wire-format prescription. #76 owns canonical AAD types, field presence, encoding, and the key-epoch lifecycle. #100/#101 own journal record semantics. Conflicts must be resolved jointly; implementations must not add ad-hoc sentinels or infer one field from another.

AEAD authenticity does not prevent replacement of the entire workspace with an older valid authenticated snapshot. This contract makes no anti-rollback claim without a trusted monotonic anchor outside attacker-replaceable workspace storage.

## 9. Validation and fail-closed rules

The manifest validator and recovery engine must reject at least:
- duplicate `FileId` entries or duplicate chunk coordinates;
- missing, extra, overlapping, or out-of-range chunk references;
- a referenced `RecordId` whose immutable `RecordGeneration` does not match;
- record purpose, workspace, file, chunk coordinate, or version-context mismatch;
- a file-generation regression within the accepted parent/target transition;
- a transaction whose parent generation is not the active committed parent;
- a manifest that claims a target generation inconsistent with its authenticated journal commit;
- a checkpoint that skips a committed transaction or includes an uncommitted transaction;
- an attempt to treat an authenticated but unreachable record as current;
- integer overflow, counter wrap, unbounded reference counts, or allocation based on unchecked persisted values;
- unknown critical fields or unsupported schema/version values.

A failure must not result in partial plaintext publication or a mixed-generation view. Complete-record authentication failure or an impossible generation/reference relationship fails closed. Handling of an incomplete terminal journal tail remains governed by #100/#101 and must not be generalized to corruption in the middle of the journal.

## 10. Required cross-owner decisions

Before this contract can be accepted:
- **Crypto / Saleh:** reconcile data-chunk AAD with immutable record reuse; define the authenticated `key_epoch` field for journal records; align restore/clone/key-epoch behavior with nonce allocation in #78.
- **Reliability / Ali:** reconcile journal parent/target generation fields, commit uncertainty, checkpoint semantics, replay idempotence, and stale/unreachable record handling with #100/#101.
- **Storage / Elman:** define the final typed generation model, manifest reference structure, identity lifecycle, and mapping between workspace and manifest generations; then bind those decisions to the accepted envelope and codec contracts.

No approval is implied by authorship or by an earlier review of ADR-0006. Approval must be explicit on the exact pull-request head.

## 11. Implementation gate

This proposal authorizes cross-owner review only. It does not authorize persistent-format or runtime implementation.

Implementation remains gated on:
- accepted ADR-0006 and this manifest/generation contract;
- reconciled and approved #76 / #78 cryptographic and nonce contracts;
- reconciled #93 platform durability contract and implementation evidence appropriate to the claimed capability;
- approved #100/#101 journal and transaction contracts;
- completed #102 cross-owner review.

No binary layout, numerical bounds, serialization format, or platform-specific durability claim is frozen here.
