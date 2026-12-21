# Team Workflow

ARK is being developed by a small, experienced three-person team. Keep process lightweight, but make security-critical review mandatory.

## Responsibility ownership

The current primary ownership map is:

- **Elman / `@ElmanCod110` — Systems Engineering and Integration:** Core foundation, system architecture, integration, repository governance, and coordination.
- **Ali / `@alieliteworks-debug` — Security Validation and Threat Model:** Threat modeling, security invariants, independent security validation, negative testing, and fuzzing evidence.
- **Saleh / `@ZeroTrace79` — Cryptography and Key Hierarchy:** Cryptographic design and implementation, KDF, key hierarchy, and cryptography-specific contracts.

These are primary accountability areas, not silos. Security validation must participate from design and implementation planning through testing and review—not only at final audit. A subsystem owner is accountable for their technical direction but does not approve their own changes.

## Storage Foundation Sprint 01 ownership overlay

For the Storage Foundation workstream, the team is using the following implementation ownership split without changing the project-wide role boundaries:

- **Elman:** Storage architecture and integration; `ark-storage` crate/workspace integration; format and versioning; bounded metadata and manifest; namespace and public Store API; Storage error mapping; durable I/O contract; final integration.
- **Saleh:** Storage-facing Crypto contract; AEAD dependency and API; key-purpose separation; nonce lifecycle; authenticated chunk-record framing; chunk encryption/decryption and random-access engine; performance baseline.
- **Ali:** Journal and transaction state machine; WAL commit path; crash recovery and replay; corruption classification; writer/read concurrency; fault-injection framework; Storage parser and recovery robustness.
- **All three:** Architecture review, end-to-end integration, exact-head validation, residual-risk disposition, and final readiness review.

Ali's Storage role includes production reliability and recovery implementation; it is not limited to validation. Saleh remains accountable for cryptographic decisions and does not own general Storage architecture. Elman coordinates architecture and integration but does not unilaterally decide Crypto or independent security findings.

The active path-to-owner mapping is maintained in [`.github/CODEOWNERS`](../../.github/CODEOWNERS). The detailed review policy, security-sensitive pair-review rule, current CI checks, and Ruleset limitations are defined in [Review Governance and Code Ownership](REVIEW_GOVERNANCE.md).

## Review rules

- No author self-approval.
- Ordinary changes require at least one independent human approval.
- Cryptography, key lifecycle, storage formats, WAL, transactions, recovery, identity/policy, IPC, filesystem mediation, and release-trust changes require at least two qualified, non-author reviewers whenever team availability permits.
- For security-sensitive changes, review the complete trust boundary, not only the changed function.
- Keep PRs small and focused.
- Record accepted design decisions in ADRs.
- Track requirements to implementation and tests.
- A green CI result is not a security audit; review evidence and residual risks.

## AI-assisted development

AI agents may inspect code, explain behavior, investigate issues, suggest implementation approaches, and implement bounded engineering changes for human review. They do not approve their own code, decide security policy, or replace human threat analysis.

The [AI Usage and Human Contribution Policy](AI_USAGE_POLICY.md) is currently proposed and subject to review and approval. If approved, its restrictions on AI-generated project communication and its requirements for human authorship and accountability will apply. Until then, do not describe the proposal as an accepted project-wide governance rule. Follow [AGENTS.md](../../AGENTS.md) for the current instructions to AI agents. Every agent task ends with actual validation evidence and a residual-risk summary.

## Definition of done

A change is done only when code, tests, docs, compatibility, security review (when required), and implementation status agree. "Compiles" alone is not done.
