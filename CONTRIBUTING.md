# Contributing to ARK

## Project status

ARK is an early-stage security-sensitive project. Architecture and specifications are being established before production implementation. A green build or passing unit tests do not constitute a security audit.

## Before starting

1. Read AGENTS.md.
2. Read docs/README.md and the relevant architecture/security specifications.
3. Search existing code, issues, branches, and ADRs before proposing a new abstraction.
4. Confirm whether the requested behavior is an accepted decision, a proposal, or an unresolved design question.
5. For security-sensitive changes, agree on the threat-model impact before implementation.

## Branch and pull-request workflow

- Use a focused branch named by area, such as feat/runtime-lifecycle, fix/policy-cache-invalidation, or docs/architecture-map.
- Do not push directly to main.
- Keep each PR focused and explain the user-visible behavior, design rationale, security implications, compatibility impact, and migration needs.
- Link related issues and ADRs.
- Include tests and documentation updates.
- Do not merge a PR with unresolved critical/high security findings, failing required checks, or unreviewed changes to cryptographic, authorization, recovery, or storage-format code.
- At least one independent review is required for ordinary changes. Cryptography, key management, broker, policy, identity, recovery, and storage-format changes require review by at least two qualified team members whenever team availability permits; the author cannot count as their own reviewer.

See [Review Governance and Code Ownership](docs/development/REVIEW_GOVERNANCE.md) for the active path ownership map, detailed review scope, main-branch Ruleset baseline, and current enforcement limitations. CODEOWNERS routes review requests; the Ruleset controls which reviews and checks block merging.

## AI usage and human contribution

The [AI Usage and Human Contribution Policy](docs/development/AI_USAGE_POLICY.md) is currently proposed and subject to review and approval. It must not be represented as an already accepted governance decision. If approved, it will apply to all current and future contributors and to AI tools used for ARK work.

The proposed policy permits AI assistance with engineering tasks while keeping contributors responsible for understanding and verifying submitted work. It also requires contributors to formulate project communications themselves, including issues, pull request descriptions, review comments, technical responses, and progress reports. AI assistance is limited to language support on text whose substance the contributor has already written; it must not supply the underlying reasoning or produce a ready-to-submit communication on the contributor's behalf.

