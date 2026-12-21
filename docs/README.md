# ARK Documentation Index

This documentation is the shared engineering baseline for human contributors and AI coding agents.

## Read order

1. Repository-root AGENTS.md — mandatory rules for developers and AI agents.
2. Repository-root DEVELOPMENT.md — developer workflow.
3. development/AI_USAGE_POLICY.md — proposed rules for AI assistance, human authorship, and contributor accountability; subject to review and approval.
4. architecture/ARCHITECTURE.md — system boundaries and data flows.
5. architecture/CRATE_BOUNDARIES_AND_DEPENDENCIES.md — proposed Rust crate map and dependency direction.
6. architecture/SECURITY_INVARIANTS.md — properties that implementations must preserve.
7. security/THREAT_MODEL.md — assets, actors, trust boundaries, threats, and explicit limitations.
8. Relevant subsystem specifications.
9. decisions/ — accepted and proposed Architecture Decision Records.

## Contributor references

- development/DEVELOPER_GUIDE.md — implementation status and engineering sequence.
- development/TEAM_WORKFLOW.md — ownership and review workflow.
- development/COMMIT_CONVENTIONS.md — commit header and retained-history rules.

## Subsystem specifications

- cryptography/CRYPTOGRAPHY.md — cryptographic goals, key hierarchy, chunk requirements, and open design gates.
- security/ARGON2ID_SECURITY_CONTRACT.md — Argon2id salt lifecycle, input/output contract, parameter bounds, and calibration methodology.
- security/HKDF_DOMAIN_SEPARATION_CONTRACT.md — HKDF IKM provenance limits and registered ARK/v1 purpose semantics.
- security/STORAGE_AEAD_KEY_CONTEXT_CONTRACT.md — proposed Storage AEAD (XChaCha20-Poly1305), opaque key-context, canonical AAD, and nonce reservation contract (ST-06).
- security/KDF_CONTRACT_GATE_DISPOSITION.md — CCB-01..07 disposition, deferred owners, and PR #3/#28 reconciliation.
- security/KDF_HANDOFF_REPORT.md — delivery summary, validation limitations, follow-ups, and human-review gates.
- reviews/CRYPTO_SECURITY_INTEGRATION_AUDIT.md — selected Crypto/Security Validation ancestry, porting decisions, integration evidence, and remaining merge gates.
- storage/STORAGE_AND_RECOVERY.md — encrypted storage requirements, working sets, journal, transactions, and crash consistency.
- storage/STORAGE_ARCHITECTURE.md — proposed Storage implementation architecture, format/transaction contracts, ownership, security boundaries, and open decisions.
- storage/MANIFEST_GENERATION_CONTRACT.md — proposed manifest authority, logical/physical generation semantics, immutable record reuse, snapshot consistency, and journal/recovery linkage.
- storage/STORAGE_SPRINT_01.md — seven-day Storage Foundation task plan, dependency graph, ownership, and acceptance gates.
- storage/JOURNAL_RECORD_SCHEMA.md — proposed authenticated journal record schema (`ST-13.1` / `#100`).
- storage/TRANSACTION_STATE_MACHINE.md — proposed transaction lifecycle, legal/illegal transitions, and crash boundaries (`ST-13.2` / `#101`).
- runtime/RUNTIME_MODES.md — Development Mode and Execution Mode.
- packages/PORTABLE_PACKAGE_FORMAT.md — portable encrypted export/import.
- recovery/RECOVERY.md — Recovery Key, Recovery File, and Trusted Device.

## Decision status vocabulary

- ACCEPTED: explicitly agreed architectural direction; implementation details may still require validation.
- PROPOSED: candidate direction requiring review/approval.
- OPEN: unresolved; do not implement an assumption as a settled contract.
- DEFERRED: intentionally postponed.
- SUPERSEDED: replaced by a later ADR.

Acceptance of an architectural direction does not mean the feature is implemented, audited, or production-ready.

## Project-wide decisions currently treated as accepted

- Rust is the primary implementation language.
- Cross-platform target: Windows, Linux, and macOS; implementation order is Windows, Linux, then macOS.
- Modular Rust workspace with OS-specific backends; avoid premature process separation.
- Development Mode and Execution Mode have distinct access models.
- Development Mode uses a limited active working set backed by encrypted durable storage and a crash-recoverable journal design.
- Execution Mode grants explicit resource/directory scopes rather than attempting to infer every dynamic source dependency.
- Identity verification and authorization are separate; default deny.
- UI is not a security authority.
- Cryptography uses established constructions and maintained libraries; no home-grown algorithms.
- XChaCha20-Poly1305, Argon2id, HKDF-SHA-256, and OS CSPRNG are the selected primitive families, subject to final library/version/parameter review.
- Chunked random-access authenticated storage is required; exact format, chunk sizing, and nonce allocation remain engineering gates.
- Recovery has three planned routes: independent per-workspace Recovery Key, Recovery File containing protected recovery wrappers/metadata, and Trusted Device with a device-specific private key.
- Portable packages are encrypted and independently credentialed per package. Exporting/copying already encrypted package bytes does not require decrypting the workspace.
- Standard, Elevated, and Critical classify operation sensitivity and step-up requirements; they are not separate encryption strengths.
- Target GUI direction: Tauri with Rust backend and TypeScript frontend; final capability model and implementation are still subject to review.
- MVP target: a real PHP project edited through VS Code and served by Apache using controlled ARK runtime access.

## Important non-guarantees

- No promise of zero bugs or universal compatibility.
- No protection guarantee against a fully compromised OS/kernel or privileged attacker.
- No guarantee that plaintext already delivered to an authorized application cannot be copied or exfiltrated.
- No claim that deleting a temporary plaintext file securely erases all copies from SSDs, caches, swap, snapshots, or crash dumps.
- No claim that a shutdown hook can guarantee data persistence during sudden power loss.
