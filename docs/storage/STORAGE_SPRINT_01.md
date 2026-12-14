# Storage Foundation — Sprint 01

**Status:** Proposed execution plan; starts only after the Storage Architecture proposal receives owner review.  
**Target window:** Seven calendar days from team kickoff.  
**Repository baseline:** `main` at `e03367a9e0cbda94c76fa41dd88823d3a0f815a0`.  
**Parent tracker:** Create a dedicated GitHub Epic for this sprint; implementation issues use the `[ST-NN]` prefix.

## 1. Team ownership

| Owner | Implementation ownership |
|---|---|
| Elman / `@ElmanCod110` | Crate/workspace integration, format/versioning, metadata and manifest, namespace, public API, error mapping, platform I/O contract, final integration |
| Saleh / `@ZeroTrace79` | AEAD production API and library, key-context and nonce lifecycle, authenticated chunk record, chunk read/write engine, performance baseline |
| Ali / `@alieliteworks-debug` | Journal and transaction state machine, durable commit path, recovery and replay, corruption handling, locking/concurrency, fault injection, parser/failure robustness |

Each issue has one accountable implementation owner unless explicitly marked joint. Ownership does not waive cross-review. Security-sensitive changes require two qualified non-author reviewers whenever team availability permits. Authors never approve their own PRs.

## 2. Dependency graph

```mermaid
flowchart TD
  ST01[ST-01 crate scaffold] --> ST02[ST-02 format envelope]
  ST02 --> ST03[ST-03 bounded metadata codec]
  ST02 --> ST04[ST-04 manifest and namespace]
  ST03 --> ST05[ST-05 public Store API]
  ST04 --> ST05

  ST06[ST-06 AEAD contract and selection] --> ST07[ST-07 AEAD implementation and KAT]
  ST07 --> ST08[ST-08 nonce lifecycle]
  ST08 --> ST09[ST-09 authenticated record framing]
  ST09 --> ST10[ST-10 chunk engine]
  ST04 --> ST11[ST-11 chunk index and partial updates]
  ST10 --> ST11

  ST03 --> ST12[ST-12 integrity verification]
  ST09 --> ST12
  ST10 --> ST12

  ST13[ST-13 journal state machine] --> ST14[ST-14 durable WAL commit]
  ST23[ST-23 durable I/O contract] --> ST14
  ST14 --> ST15[ST-15 recovery and replay]
  ST15 --> ST16[ST-16 corruption and tail policy]
  ST13 --> ST17[ST-17 writer/read concurrency]
  ST05 --> ST17

  ST14 --> ST18[ST-18 fault injection]
  ST15 --> ST18
  ST17 --> ST18
  ST14 --> ST19[ST-19 checkpoint and compaction]
  ST15 --> ST19

  ST05 --> ST20[ST-20 safe error mapping]
  ST12 --> ST20
  ST14 --> ST20
  ST03 --> ST21[ST-21 fuzz/property tests]
  ST09 --> ST21
  ST15 --> ST21
  ST10 --> ST22[ST-22 performance baseline]
  ST11 --> ST22

  ST18 --> ST24[ST-24 end-to-end integration]
  ST19 --> ST24
  ST21 --> ST24
  ST22 --> ST24
  ST20 --> ST24
  ST23 --> ST24
  ST24 --> ST25[ST-25 final acceptance and handoff]
```

The graph is a dependency guide, not a requirement to serialize all coding. Owners may work in parallel only after the required interfaces and security decisions are reviewed.

## 3. Issue catalogue

### Architecture and Storage API — Elman

| ID | Issue title | Depends on | Target |
|---|---|---|---|
| ST-01 | Register `ark-storage` in the workspace with a minimal crate scaffold | Architecture review | Day 1 |
| ST-02 | Define the versioned Storage envelope and physical-format ADR | ST-01 | Day 1–2 |
| ST-03 | Implement canonical bounded metadata encoding and parsing | ST-02 | Day 2 |
| ST-04 | Define and implement the authenticated manifest and namespace model | ST-02 | Day 2 |
| ST-05 | Define the public Store lifecycle and bounded read/write API | ST-03, ST-04 | Day 3 |
| ST-11 | Implement the authenticated chunk index and copy-on-write partial file updates | ST-04, ST-10 | Day 5 |
| ST-20 | Map Storage failures to typed, secret-safe error categories | ST-05, ST-12, ST-14 | Day 6 |
| ST-23 | Define durable I/O and flush semantics with a platform capability matrix | Architecture review | Day 1–3 |

### Crypto and Chunk Engine — Saleh

| ID | Issue title | Depends on | Target |
|---|---|---|---|
| ST-06 | Specify the Storage AEAD/key-context API and approve the upstream implementation | Architecture review | Day 1 |
| ST-07 | Implement the reviewed AEAD API with independent known-answer tests | ST-06 | Day 2 |
| ST-08 | Specify and implement crash-safe nonce allocation and key-epoch lifecycle | ST-07 | Day 3 |
| ST-09 | Implement authenticated chunk-record framing and canonical associated data | ST-02, ST-08 | Day 3 |
| ST-10 | Implement authenticated random-access chunk read/write operations | ST-09 | Day 4 |
| ST-22 | Build reproducible Storage benchmarks and establish chunk-size candidates | ST-10, ST-11 | Day 6 |

### Reliability, Transactions, and Security Engineering — Ali

| ID | Issue title | Depends on | Target |
|---|---|---|---|
| ST-12 | Implement Storage integrity verification and fail-before-release behavior | ST-03, ST-09, ST-10 | Day 4 |
| ST-13 | Define the authenticated journal schema and transaction state machine | ST-02, ST-06, ST-23 | Day 2 |
| ST-14 | Implement bounded WAL append and the durable commit boundary | ST-13, ST-23 | Day 3 |
| ST-15 | Implement bounded, idempotent recovery scanning and committed replay | ST-14 | Day 4 |
| ST-16 | Implement terminal-tail classification and fail-closed corruption handling | ST-15 | Day 5 |
| ST-17 | Implement v1 single-writer exclusion and consistent reader snapshots | ST-05, ST-13 | Day 5 |
| ST-18 | Build deterministic fault-injection support for write/flush/commit/recovery | ST-14, ST-15, ST-17 | Day 6 |
| ST-19 | Implement authenticated checkpoint, snapshot publication, and safe compaction | ST-14, ST-15 | Day 6 |
| ST-21 | Add API-connected parser fuzzing, property tests, and adversarial corpora | ST-03, ST-09, ST-15 | Day 6 |

### Joint integration and acceptance

| ID | Issue title | Accountable owner | Depends on | Target |
|---|---|---|---|---|
| ST-24 | Add end-to-end Storage integration tests and cross-platform CI coverage | All three; Ali coordinates tests | ST-12, ST-16, ST-18, ST-19, ST-20, ST-21, ST-22, ST-23 | Day 7 |
| ST-25 | Complete independent Storage security review and Foundation handoff | All three; Elman coordinates | ST-24 | Day 7 |

## 4. Per-issue requirements

Every implementation issue must include:

- exact owned files/modules and explicit out-of-scope boundaries;
- a dependency list using the `[ST-NN]` identifiers above;
- affected security invariants and trust boundaries;
- positive tests, negative tests, and failure behavior;
- exact commands and environments actually used;
- platform limitations and residual risks;
- handoff/API impact on the other two owners.

No issue may claim completion based only on documentation, mocks, compilation, or a happy-path round trip. A task is complete when its acceptance criteria and independent review requirements are met.

## 5. Seven-day execution cadence

| Day | Main focus | Parallel ownership |
|---|---|---|
| 1 | Review architecture, register crate, approve Crypto and durable-I/O contracts | Elman: crate + format; Saleh: AEAD contract; Ali: transaction model review |
| 2 | Freeze initial format/metadata and transaction states; begin AEAD implementation | Elman: codec + manifest; Saleh: AEAD + KAT; Ali: journal schema |
| 3 | Establish nonce and record contracts; implement first durable transaction path | Elman: Store API + I/O contract; Saleh: nonce + record framing; Ali: WAL commit |
| 4 | Make random-access storage and recovery work end-to-end in a controlled prototype | Elman: API/index integration; Saleh: chunk engine; Ali: recovery + integrity |
| 5 | Add partial updates, corruption rules, and concurrency semantics | Elman: index + errors; Saleh: fix integration defects; Ali: tail policy + locking |
| 6 | Fault injection, compaction, fuzz/property tests, and performance baselines | Elman: errors/integration; Saleh: benchmarks; Ali: fault/recovery/fuzz |
| 7 | Cross-platform exact-head CI, integrated tests, independent review, residual-risk handoff | All three |

This cadence is aggressive. If an upstream security decision, real platform durability test, or independent review is unavailable, the dependent feature is not counted as accepted merely to meet the date.

## 6. Sprint acceptance gates

### Required for the Storage Foundation target

- `ark-storage` is a real workspace member with a reviewed dependency graph.
- Format and metadata parsing are canonical, versioned, bounded, and fail closed.
- The Crypto owner has approved the production AEAD and nonce lifecycle; real production API tests pass.
- Chunk writes and reads authenticate before plaintext is released.
- Partial file updates preserve unrelated chunks and correct file generations.
- Acknowledged durable commits survive the documented supported crash/restart test matrix.
- Recovery is deterministic, bounded, and idempotent.
- Corruption and authentication failures cannot silently produce a successful open/read.
- Writer exclusion and reader snapshots have documented semantics.
- Fault injection covers each commit and checkpoint boundary.
- Parser fuzz/property tests and benchmark baselines exist.
- Exact-head CI is green on Windows, Linux, macOS, and the workspace MSRV.
- Two qualified non-author reviews are recorded for security-sensitive changes when team availability permits.
- Known platform gaps, residual risks, and non-guarantees are documented.

### Explicitly not a Sprint 01 acceptance claim

- complete Windows/Linux/macOS filesystem mediation;
- secure deletion of all plaintext or ciphertext remnants;
- guaranteed persistence for data not yet committed;
- anti-rollback against an attacker who can replace the entire local Storage state;
- multi-writer or distributed transactions;
- production readiness of the whole ARK application.

## 7. Work sequencing and merge policy

- Keep one focused branch and PR per coherent issue or tightly coupled issue group.
- Do not push directly to `main`.
- Do not merge a Storage implementation PR before its prerequisite contract/ADR is accepted.
- Crypto implementation PRs require Saleh ownership and independent review; Storage must not copy or duplicate crypto internals.
- Journal/recovery PRs require Ali ownership and Elman/Saleh review of the format and cryptographic boundary.
- Integration PRs must state the exact base SHA and exact validation head.
- Do not close an issue until its implementation, tests, security evidence, and handoff report are complete.
- Preserve the existing open Issues and PRs. This Sprint creates new tracking items and does not rewrite, close, reassign, or repurpose existing items.

## 8. Current repository boundary

At the baseline commit, the workspace contains `ark-core` and `ark-crypto`. The latter currently provides KDF functionality; it does not yet provide the complete AEAD, Storage-key, nonce, or authenticated-record API required by this Sprint. The architecture must not imply otherwise.

## 9. GitHub tracking links

The parent Epic and all execution issues are live. The ST identifiers below are stable references used throughout this plan.

- [ST-00 — #70](https://github.com/RhinoGuard/ARK/issues/70)
- [ST-01 — #71](https://github.com/RhinoGuard/ARK/issues/71)
- [ST-02 — #72](https://github.com/RhinoGuard/ARK/issues/72)
- [ST-03 — #73](https://github.com/RhinoGuard/ARK/issues/73)
- [ST-04 — #74](https://github.com/RhinoGuard/ARK/issues/74)
- [ST-05 — #75](https://github.com/RhinoGuard/ARK/issues/75)
- [ST-06 — #76](https://github.com/RhinoGuard/ARK/issues/76)
- [ST-07 — #77](https://github.com/RhinoGuard/ARK/issues/77)
- [ST-08 — #78](https://github.com/RhinoGuard/ARK/issues/78)
- [ST-09 — #79](https://github.com/RhinoGuard/ARK/issues/79)
- [ST-10 — #80](https://github.com/RhinoGuard/ARK/issues/80)
- [ST-11 — #81](https://github.com/RhinoGuard/ARK/issues/81)
- [ST-12 — #82](https://github.com/RhinoGuard/ARK/issues/82)
- [ST-13 — #83](https://github.com/RhinoGuard/ARK/issues/83)
- [ST-14 — #84](https://github.com/RhinoGuard/ARK/issues/84)
- [ST-15 — #85](https://github.com/RhinoGuard/ARK/issues/85)
- [ST-16 — #86](https://github.com/RhinoGuard/ARK/issues/86)
- [ST-17 — #87](https://github.com/RhinoGuard/ARK/issues/87)
- [ST-18 — #88](https://github.com/RhinoGuard/ARK/issues/88)
- [ST-19 — #89](https://github.com/RhinoGuard/ARK/issues/89)
- [ST-20 — #90](https://github.com/RhinoGuard/ARK/issues/90)
- [ST-21 — #91](https://github.com/RhinoGuard/ARK/issues/91)
- [ST-22 — #92](https://github.com/RhinoGuard/ARK/issues/92)
- [ST-23 — #93](https://github.com/RhinoGuard/ARK/issues/93)
- [ST-24 — #94](https://github.com/RhinoGuard/ARK/issues/94)
- [ST-25 — #95](https://github.com/RhinoGuard/ARK/issues/95)
