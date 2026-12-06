# ARK Review Governance and Code Ownership

**Status:** Proposed repository policy, submitted for review  
**Applies to:** `RhinoGuard/ARK`  
**Default protected branch:** `main`  
**Last repository-state inspection:** 2026-12-07

This document defines review ownership and the intended merge controls for ARK. It does not claim that a control is active merely because it is documented. The `.github/CODEOWNERS` file routes ownership requests; the GitHub Ruleset separately determines which reviews and checks are mandatory.

## 1. Goals

- Make subsystem accountability explicit without turning ownership into exclusive authority.
- Require review by someone other than the author.
- Bring security validation into design and implementation review, not only final audit.
- Prevent a green CI result or a documentation statement from being treated as proof of security.
- Keep review requirements proportional while preserving stronger review for security-sensitive changes.
- Avoid assigning owners to planned directories that do not yet exist.

## 2. Current team accountability

| GitHub account | Primary role | Primary accountability |
|---|---|---|
| `@ElmanCod110` | Systems Engineering / Project Integration | Core foundation, system architecture, integration, repository governance, and final coordination |
| `@alieliteworks-debug` | Security Validation / Threat Model | Threat modeling, security invariants, independent security validation, negative testing, and fuzzing evidence |
| `@ZeroTrace79` | Cryptography / Key Hierarchy | Cryptographic design and implementation, KDF, key hierarchy, and cryptography-specific contracts |

Subsystem accountability and CODEOWNERS routing are related but not identical. Ali is included as an independent security-validation code owner across the current repository so that changes authored by the systems owner can still receive an eligible code-owner review. Saleh is included on the cryptography-specific paths alongside Ali. Listing multiple owners does not make every listed person a subsystem implementation owner.

Ownership does not grant unilateral merge authority, permit self-approval, or remove the need for independent review.

## 3. Proposed CODEOWNERS mapping

The mapping below intentionally covers paths that exist on the inspected `main` branch. Multiple owners are listed to ensure that a PR author who is also a subsystem owner cannot leave a path with no eligible independent code owner.

| Existing path | CODEOWNERS | Accountability / review purpose |
|---|---|---|
| All paths not matched by a more specific rule | `@ElmanCod110`, `@alieliteworks-debug` | Systems ownership plus independent security-validation coverage |
| `.github/`, `AGENTS.md`, `CONTRIBUTING.md`, `SECURITY.md` | `@ElmanCod110`, `@alieliteworks-debug` | Repository workflow, contributor policy, and governance |
| `crates/ark-core/` | `@ElmanCod110`, `@alieliteworks-debug` | Current materialized Core foundation and security-boundary review |
| `docs/architecture/`, `docs/development/` | `@ElmanCod110`, `@alieliteworks-debug` | Architecture and engineering workflow |
| `docs/decisions/ADR-0005-core-foundation.md` | `@ElmanCod110`, `@alieliteworks-debug` | Accepted Core foundation decision |
| `docs/cryptography/`, `docs/decisions/ADR-0003-crypto-and-key-hierarchy.md` | `@ZeroTrace79`, `@alieliteworks-debug` | Cryptographic subsystem ownership plus independent security review |
| `docs/security/`, `docs/testing/`, `docs/architecture/SECURITY_INVARIANTS.md` | `@alieliteworks-debug`, `@ElmanCod110` | Threat model, security validation, invariants, testing, and systems integration |

The file uses a default owner followed by narrower path rules. In GitHub CODEOWNERS, the last matching rule takes precedence. The more specific entries therefore replace the default owner list for their paths.

All three accounts were checked against the repository collaborator-permission endpoint on the inspection date: `@ElmanCod110` has admin access; `@alieliteworks-debug` and `@ZeroTrace79` have write access. CODEOWNERS owners must retain write access for review requests to work.

GitHub treats a list of multiple code owners as an eligible owner set; it does not require every listed owner to approve. The CODEOWNERS requirement therefore provides at least one eligible owner review, not two approvals.

## 4. Planned components are not active ownership paths

The architecture currently describes future boundaries such as `ark-crypto`, `ark-storage`, `ark-identity`, `ark-policy`, `ark-broker`, `ark-runtime`, platform adapters, package, and recovery components. These are planned boundaries, not all materialized directories on the inspected `main` branch.

Do not add speculative CODEOWNERS patterns for directories that do not exist yet. When a future subsystem is approved and its real directory is introduced:

1. Confirm its accountable owner in the relevant issue or ADR.
2. Confirm that the owner has repository write access.
3. Add the exact path to `.github/CODEOWNERS` in the same PR that introduces the subsystem (or its first substantive files).
4. Include the ownership change in the PR summary and request an independent review.
5. Update this document if the responsibility map changes.

A planned architecture label alone does not establish an implementation owner.

## 5. Review requirements

### 5.1 Ordinary changes

- At least one independent human approval is required.
- The author cannot approve their own PR or count as an independent reviewer.
- Reviewers must inspect the current PR head, not rely on an approval/comment attached to an older commit.
- Changes pushed after approval must be re-reviewed where the change affects the reviewed result.
- Review threads that identify required corrections must be resolved before merge.

### 5.2 Security-sensitive changes

The following changes require at least two qualified, non-author human reviewers whenever the team has the availability to provide them:

- cryptographic algorithms, KDFs, key hierarchy, key lifecycle, secret handling, and nonce management;
- encrypted storage formats, transaction/WAL behavior, recovery, and portable package formats;
- identity verification, authorization policy, broker boundaries, IPC, sessions, and revocation;
- filesystem mediation, platform enforcement, process identity, and release/update trust;
- changes that weaken or redefine a security invariant or threat-model assumption.

For these changes, one reviewer should cover the accountable subsystem and another should provide independent security or cross-boundary review. The author never counts toward the two approvals. If the assigned owner authored the change, the review must come from other qualified members; ownership does not waive independence.

The current repository Ruleset cannot express a different approval count for individual file paths. Therefore, the two-reviewer requirement for security-sensitive PRs is a team merge gate and must be checked explicitly during review. A single CODEOWNERS approval must not be represented as proof that the two-reviewer requirement has been met.

### 5.3 Scope of review

Review the complete affected trust boundary, not only the changed lines. Check at least:

- consistency with accepted ADRs and security invariants;
- input bounds, failure behavior, and fail-closed behavior where applicable;
- tests for negative, malformed, stale, concurrent, and interrupted cases where relevant;
- dependency and feature changes, including transitive impact;
- documentation claims against actual code and test evidence;
- unresolved review threads and residual risks.

CI success is necessary evidence for the checks that ran; it is not an independent security audit.

## 6. Required merge controls for the main branch

The active ruleset inspected on 2026-12-07 is `ARK-Main-Protection` (ID `27117937`), scoped to `~DEFAULT_BRANCH` and set to `active` enforcement. Its observed configuration is:

| Current rule or parameter | Observed value |
|---|---|
| Pull request rule | Present |
| Required approving reviews | 0 |
| Required CODEOWNER review | Disabled |
| Dismiss stale reviews on push | Disabled |
| Require approval of most recent reviewable push | Disabled |
| Require review-thread resolution | Disabled |
| Explicit required reviewer list | Empty |
| Review dismissal restriction | Disabled |
| Extra approval for unattributed changes | Enabled |
| Allowed merge methods in the ruleset | `merge`, `squash`, `rebase` |
| Required status checks | Empty |
| Strict required status checks | Disabled |
| Do not enforce required checks on creation | Disabled |
| Deletion protection | Enabled |
| Non-fast-forward protection | Enabled |
| Required linear history | Enabled |
| Bypass actors | None; current-user bypass is `never` |

The enabled extra-approval rule for unattributed changes is recorded as observed; do not treat it as a substitute for CODEOWNER review or the security-sensitive pair-review rule. The current Ruleset's merge-method allowlist includes merge commits, but the separate required-linear-history rule remains in force; follow the repository's linear-history-compatible merge guidance.
The intended configuration to apply after this policy is accepted is:

| Control | Intended value |
|---|---|
| Require pull request before merging | Enabled |
| Required approving reviews | 1 for ordinary PRs |
| Require review from Code Owners | Enabled |
| Dismiss stale approvals on new pushes | Enabled |
| Require approval of most recent reviewable push | Enabled |
| Require review-thread resolution | Enabled |
| Required status checks | All five current CI jobs listed below |
| Strict required status checks | Enabled (branch must be up to date) |
| Deletion protection | Keep enabled |
| Non-fast-forward protection | Keep enabled |
| Required linear history | Keep enabled |
| Bypass actors | None unless a separately approved exception is documented |

The one-approval Ruleset baseline does not automatically enforce the two-reviewer security-sensitive rule in Section 5.2. That additional approval count must be verified manually unless the repository later adopts a control capable of enforcing path-sensitive review counts.

### 6.1 Current CI jobs to require

The current `.github/workflows/ci.yml` defines these five jobs:

1. `Validate commit messages` (pull-request event)
2. `Rust checks (Ubuntu)`
3. `Rust checks (Windows)`
4. `Rust checks (macOS)`
5. `Minimum supported Rust version`

When configuring required status checks, select the exact check-run contexts reported by GitHub for successful runs of the current workflow. Do not invent or manually approximate context names. If a job is renamed, update the Ruleset and this document together.

## 7. Merge decision

A PR is eligible for merge only when all applicable conditions hold:

- it targets the intended base branch and has a focused scope;
- required CI checks pass on the current head;
- the required independent approval(s) exist for the current changes;
- CODEOWNER review is present when required by the Ruleset;
- security-sensitive pair-review is satisfied where applicable;
- all required review threads are resolved;
- no unresolved Critical/High security finding blocks the change;
- documentation, implementation status, and evidence agree;
- the merge method follows `CONTRIBUTING.md` and the repository's linear-history rule.

A mergeable GitHub status, green CI, or a closed issue does not independently satisfy these conditions.

## 8. Change control and current limitations

This PR introduces the CODEOWNERS mapping and documents the review policy. It does **not** change repository Ruleset settings, branch protection, permissions, team membership, or bypass actors.

The Ruleset configuration is a separate repository-administration change. Apply it only after the team reviews and accepts this ownership map and review policy. After configuration, verify the effective rules on `main` and test that:

1. a PR without the required approval cannot merge;
2. a change under a CODEOWNERS path requests the correct owner and is blocked without the required owner review;
3. a new push invalidates stale approval as configured;
4. each required CI check is enforced;
5. unresolved review threads block merging.

Record the observed results. Do not describe the controls as enforced until these checks have been performed successfully.
