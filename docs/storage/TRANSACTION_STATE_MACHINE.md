# ARK Storage Transaction State Machine

**Status:** PROPOSED — complete specification submitted for cross-subsystem review (`ST-13.2` / Issue `#101`).  
**Parent Issue:** [`#83` (`ST-13`)](https://github.com/RhinoGuard/ARK/issues/83)  
**Deliverable For:** [`#101` (`ST-13.2`)](https://github.com/RhinoGuard/ARK/issues/101)  
**Accountable Owner:** Ali / `@alieliteworks-debug`  
**Required Reviewers:** Saleh / `@ZeroTrace79` (Crypto/nonce interactions); Elman / `@ElmanCod110` (generation/manifest and durable I/O boundaries)  
**Baseline:** `main` at `d35fcae48a` (`2026-12-15`)  
**Related Specifications:** [STORAGE_ARCHITECTURE.md](STORAGE_ARCHITECTURE.md), [JOURNAL_RECORD_SCHEMA.md](JOURNAL_RECORD_SCHEMA.md), `ADR-0006` (proposed in PR `#123`)

> **Reviewability & Open-Contract Boundary:** This specification defines the transaction lifecycle, legal/illegal state transitions, and crash-recovery boundaries for `ST-13`. It keeps Crypto (`ST-06` / `#76`, `ST-08` / `#78`) and Platform Durable I/O (`ST-23` / `#93`) contracts **OPEN** and makes no unapproved assumptions about AEAD internals, nonce allocation, or OS-specific flush primitives.

---

## 1. Core Durability Invariant

> **No transaction is considered committed before its `TxCommit` record has been authenticated, appended to the journal, and confirmed durable across `JournalFlushBarrier` (`ST-23`), after all referenced data/metadata records have crossed `DataFlushBarrier` (`ST-23`).**

The state machine strictly separates five distinct milestones that must never be conflated:

1. **Data/Metadata Record Write** (immutable encrypted records written; nonces permanently consumed)
2. **Data Flush** (`DataFlushBarrier` satisfied)
3. **Commit Record Append** (`TxCommit` written to journal — still volatile/uncommitted)
4. **Journal Flush / Durable Commit Point** (`JournalFlushBarrier` satisfied — point of no return)
5. **Checkpoint Publication** (replacement manifest/index validated, flushed, atomically published, and `CheckpointMarker` flushed)

---

## 2. Transaction States

| State | Persistence Level | Meaning |
|---|---|---|
| `Init` | In-memory only | Request validated, single-writer lease verified (`ST-17`), bounds checked |
| `WritingData` | Volatile encrypted records | Encrypting and writing immutable chunk/metadata records (nonces reserved; never rolled back) |
| `JournaledOps` | Journal volatile/appended | `TxBegin` and `TxOp[0..n-1]` appended in strict `journal_seq` and `op_index` order |
| `DataFlushed` | Data durable, Tx uncommitted | All referenced data/metadata records have crossed `DataFlushBarrier` (`ST-23`) |
| `CommitAppended` | Commit record written, **not yet durable** | `TxCommit` appended to journal; caller must **not** receive commit success yet |
| `CommitOutcomeUnknown` | **Indeterminate (recovery required)** | `TxCommit` was appended and either `JournalFlushBarrier` failed or a crash occurred; caller success is **prohibited** and outcome is resolved solely by recovery (`ST-15`/`ST-16`, aligned with `ADR-0007`) |
| `CommittedDurable` | **Durably committed** | `TxCommit` crossed `JournalFlushBarrier` (`ST-23`); recovery **must** preserve/replay this transaction |
| `Checkpointed` | Published & reclaimable | Manifest/index for `target_manifest_generation` published and `CheckpointMarker` durable (`ST-19`) |
| `Aborted` | Terminal (non-committed) | Transaction cancelled, failed pre-commit, or resolved by recovery as lacking a complete valid `TxCommit` |
| `FailedClosed` | Terminal error state | Illegal transition, sequence/generation conflict, missing prerequisite data, or integrity failure detected; store halts safely |

---

## 3. State Transition Diagram

```mermaid
stateDiagram-v2
    [*] --> Init: begin_tx (writer lease + bounds valid)
    Init --> WritingData: reserve nonces & write immutable records
    Init --> Aborted: validation failure / cancel

    WritingData --> JournaledOps: append TxBegin + TxOp[0..n-1]
    WritingData --> Aborted: crypto/write error or crash (nonces stay consumed)

    JournaledOps --> DataFlushed: DataFlushBarrier succeeds
    JournaledOps --> Aborted: append/flush error or explicit TxAbort

    DataFlushed --> CommitAppended: append TxCommit(op_count, final_op_seq)
    DataFlushed --> Aborted: flush/append error or explicit TxAbort

    CommitAppended --> CommittedDurable: JournalFlushBarrier succeeds
    CommitAppended --> CommitOutcomeUnknown: crash or JournalFlushBarrier failure

    CommitOutcomeUnknown --> CommittedDurable: recovery finds complete valid TxCommit + durable prerequisite data
    CommitOutcomeUnknown --> Aborted: recovery finds absent or incomplete/torn TxCommit
    CommitOutcomeUnknown --> FailedClosed: recovery finds corruption, missing data, or generation conflict

    CommittedDurable --> Checkpointed: publish manifest/index + durable CheckpointMarker
    CommittedDurable --> CommittedDurable: crash before checkpoint (replayed idempotently on recovery)

    Checkpointed --> [*]
    Aborted --> [*]

    JournaledOps --> FailedClosed: illegal seq/tx_id/op_index/AEAD error
    DataFlushed --> FailedClosed: illegal transition or corruption
    CommitAppended --> FailedClosed: corruption or generation conflict
```

---

## 4. Legal State Transitions

| From | Event / Trigger | Required Guard & Barrier | To | Caller / Recovery Effect |
|---|---|---|---|---|
| `(none)` | `begin_tx` | Single-writer lease held (`ST-17`); `parent_manifest_generation == active_committed_generation`; `tx_id > last_seen_tx_id` | `Init` | In-memory transaction handle created |
| `Init` | `write_records` | Resource bounds checked (`MAX_OPS_PER_TX`, chunk bounds); Crypto nonce reservation (`#78`) | `WritingData` | Immutable records written; nonces cannot be rolled back |
| `WritingData` | `append_journal_ops` | `TxBegin` then contiguous `TxOp[0..n-1]` in `journal_seq` order | `JournaledOps` | Journal records written; still uncommitted |
| `JournaledOps` | `flush_data` | `DataFlushBarrier` (`ST-23`) succeeds for every record referenced by `TxOp`s | `DataFlushed` | Safe to append `TxCommit`; still uncommitted |
| `DataFlushed` | `append_commit` | `op_count` and `final_op_seq` match observed `TxOp`s; no prior `TxCommit`/`TxAbort` for `tx_id` | `CommitAppended` | `TxCommit` written; **do not** acknowledge success yet |
| `CommitAppended` | `flush_journal_commit` | `JournalFlushBarrier` (`ST-23`) succeeds | `CommittedDurable` | **Commit acknowledged to caller**; recovery must replay |
| `CommitAppended` | `flush_journal_commit` fails or crash occurs | `JournalFlushBarrier` (`ST-23` / `ADR-0007`) returns error or process terminates | `CommitOutcomeUnknown` | **Prohibit caller success**; halt new mutations; outcome resolved solely by recovery (`ST-15`/`ST-16`) |
| `CommitOutcomeUnknown` | `resolve_via_recovery` | Recovery finds complete authenticated `TxCommit` and durable prerequisite data | `CommittedDurable` | Transaction replayed deterministically and idempotently |
| `CommitOutcomeUnknown` | `resolve_via_recovery` | Recovery finds absent or incomplete/torn terminal `TxCommit` (`ST-16`) | `Aborted` | Transaction remains uncommitted; no generation advance |
| `CommittedDurable` | `publish_checkpoint` | New manifest/index written, validated, flushed, atomically published, `CheckpointMarker` flushed (`ST-19`) | `Checkpointed` | Superseded journal records eligible for safe compaction |
| `Init` / `WritingData` / `JournaledOps` / `DataFlushed` | `abort_tx` or pre-commit error | Optional `TxAbort` appended if `TxBegin` was already written | `Aborted` | No generation advance; unreachable records left for compaction |

---

## 5. Illegal Transitions and Fail-Closed Rejection Rules

Any violation below **must** be rejected immediately and, when observed in persisted journal state during recovery or scanning (`ST-15`/`ST-16`), transitions the store to **`FailedClosed`** without exposing unauthenticated or mixed state:

| Illegal Condition | Why Rejected | Required Outcome |
|---|---|---|
| Reused or decreasing `tx_id` | Replay or transaction-identity confusion | Reject (`FailedClosed` on recovery; typed error at runtime) |
| Missing `TxBegin` before `TxOp` / `TxCommit` / `TxAbort` | Orphaned operation or forged commit | Reject (`FailedClosed`) |
| Gap or duplicate in `journal_seq` or `op_index` | Reordering, truncation, or missing operation | Reject (`FailedClosed`) |
| `TxCommit` appended before `DataFlushBarrier` completes | Commit could point to non-durable data after crash | Forbidden by runtime state machine; rejected |
| Reporting commit success or assuming abort from `CommitAppended` / `CommitOutcomeUnknown` | Failed `JournalFlushBarrier` after `TxCommit` append leaves an indeterminate outcome (`ADR-0007`) | Prohibited; must enter `CommitOutcomeUnknown` and resolve only via recovery |
| `TxCommit.op_count` or `final_op_seq` mismatch | Partial operation set would appear committed | Reject (`FailedClosed`) |
| `TxOp` or `TxAbort` for a `tx_id` that already has `TxCommit` | Post-commit mutation / replay attempt | Reject (`FailedClosed`) |
| `TxCommit` or `TxOp` after `TxAbort` for the same `tx_id` | Resurrection of an explicitly aborted transaction | Reject (`FailedClosed`) |
| `parent_manifest_generation != active_committed_generation` | Stale or conflicting generation base | Reject (`FailedClosed` / conflict error) |
| Second concurrent active writer transaction in v1 | Violates single-writer exclusion (`ST-17`) | Reject with bounded typed lock/busy error |
| `CheckpointMarker` skipping an uncheckpointed `CommittedDurable` tx | Would silently drop committed state | Reject (`FailedClosed`) |
| AEAD authentication failure on any complete record | Tampering or wrong key/epoch/AAD context | Reject (`FailedClosed`; never expose plaintext) |

---

## 6. Crash and Recovery Boundary Semantics

| Crash / Interruption Point | Durable State on Disk | Recovery (`ST-15`/`ST-16`) Behavior |
|---|---|---|
| During `WritingData` (before `TxBegin`) | Unreferenced encrypted records only | Store stays at prior committed generation; orphan records reclaimed by future compaction (`ST-19`) |
| During `JournaledOps` or `DataFlushed` (before `TxCommit`) | `TxBegin` + partial/full `TxOp`s, no `TxCommit` | Treated as uncommitted/aborted; incomplete terminal tail handled per `ST-16`; no partial state exposed |
| During `CommitAppended` (after `TxCommit` write, crash or `JournalFlushBarrier` failure) | Indeterminate (`CommitOutcomeUnknown`): `TxCommit` may be absent, torn, or present on disk | Caller success is **prohibited**. Recovery (`ST-15`/`ST-16`) resolves the outcome: if `TxCommit` is absent or an incomplete terminal tail (`ST-16`), it remains uncommitted (`Aborted`); if `TxCommit` is complete and authenticates **and** all referenced prerequisite data is durable (guaranteed when `DataFlushBarrier` completed prior to `TxCommit` append), deterministic replay proceeds (`CommittedDurable`); if `TxCommit` authenticates but prerequisite data is missing/corrupt or generation conflicts, fail closed (`FailedClosed`) |
| After `CommittedDurable`, **before** `Checkpointed` | `TxCommit` durable, manifest/checkpoint still at `parent_manifest_generation` | **Committed-but-not-checkpointed:** `ST-15` replays `TxOp`s deterministically and idempotently, validates resulting manifest/index, persists recovery checkpoint (`ST-19`), and only then opens store |
| During `Checkpoint` publication (`ST-19`) | Old checkpoint + committed journal + partial new checkpoint | Atomic publication (`ST-19`) leaves at least one valid recoverable generation; recovery re-establishes `target_manifest_generation` |

---

## 7. Open Dependencies (Kept Explicitly Open)

- **Crypto Purpose, AAD, and Nonce Lifecycle (`ST-06` / `#76`, `ST-08` / `#78` — `@ZeroTrace79`):** Nonce reservation must not roll back on transition to `Aborted`, `CommitOutcomeUnknown`, or crash recovery. `key_epoch` is reconciled as an explicit authenticated field (Field 9) of `CanonicalStorageAad` in PR `#124` (`201ff3e3`); exact reservation/epoch lifecycle mechanics remain **OPEN** under `#78`.
- **Durable I/O Barriers (`ST-23` / `#93` / `ADR-0007` — `@ElmanCod110`):** Exact OS flush calls and filesystem guarantees for `DataFlushBarrier`, `JournalFlushBarrier`, and `PublicationFlushBarrier` remain **OPEN**.
- **Single-Writer Lock / Lease Token (`ST-17` / `#87`):** Exact platform lock/lease evidence is scoped under `ST-17` after `ST-05` and `ST-13` are reviewed.
