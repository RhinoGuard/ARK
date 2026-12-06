# Team Workflow

ARK is being developed by a small, experienced three-person team. Keep process lightweight, but make security-critical review mandatory.

## Responsibility ownership

The current primary ownership map is:

- **Elman / `@ElmanCod110` — Systems Engineering and Integration:** Core foundation, system architecture, integration, repository governance, and coordination.
- **Ali / `@alieliteworks-debug` — Security Validation and Threat Model:** Threat modeling, security invariants, independent security validation, negative testing, and fuzzing evidence.
- **Saleh / `@ZeroTrace79` — Cryptography and Key Hierarchy:** Cryptographic design and implementation, KDF, key hierarchy, and cryptography-specific contracts.

These are primary accountability areas, not silos. Security validation must participate from design and implementation planning through testing and review—not only at final audit. A subsystem owner is accountable for its technical direction but does not approve their own changes.

The active path-to-owner mapping is maintained in [`.github/CODEOWNERS`](../../.github/CODEOWNERS). The detailed review policy, security-sensitive pair-review rule, current CI checks, and Ruleset limitations are defined in [Review Governance and Code Ownership](REVIEW_GOVERNANCE.md).

## Review rules

- No author self-approval.
- Ordinary changes require at least one independent human approval.
- Cryptography, key lifecycle, storage/WAL, recovery, identity/policy, IPC, filesystem mediation, and release-trust changes require at least two qualified, non-author reviewers whenever team availability permits.
- For security-sensitive changes, review the complete trust boundary, not only the changed function.
- Keep PRs small and focused.
- Record accepted design decisions in ADRs.
- Track requirements to implementation and tests.
- A green CI result is not a security audit; review evidence and residual risks.

## AI-assisted development

AI agents may inspect, explain, draft, and implement bounded changes. They do not approve their own code, decide security policy, or replace human threat analysis. Follow [AGENTS.md](../../AGENTS.md). Every agent task ends with actual validation evidence and a residual-risk summary.

## Definition of done

A change is done only when code, tests, docs, compatibility, security review (when required), and implementation status agree. "Compiles" alone is not done.
