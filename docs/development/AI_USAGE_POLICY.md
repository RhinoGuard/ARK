# AI Usage and Human Contribution Policy

**Status:** Proposed — subject to review and approval.

## 1. Purpose and scope

This policy defines how AI tools may be used in the development and maintenance of ARK. It is intended to preserve meaningful human contribution, technical accountability, and reliable project communication while allowing responsible AI-assisted engineering.

AI tools may support engineering work such as code analysis, debugging, implementation, testing, technical research, and identifying potential security issues. They do not replace a contributor's understanding, judgment, or responsibility for work submitted under that contributor's name.

This policy applies to all current and future ARK contributors and to AI tools or agents used for ARK-related work. Contributors are responsible for making the tools they use aware of this policy. AI tools operating in the repository must read and follow it.

## 2. Human ownership of engineering work

AI assistance is permitted in engineering tasks, but the contributor remains responsible for the resulting work.

Before submitting AI-assisted work, a contributor must:
- Understand the relevant behavior, design, and security implications.
- Review the complete change rather than relying on an AI summary.
- Verify important claims against the source code, specifications, tests, and other authoritative project material.
- Run the checks they report as completed and describe their results accurately.
- Be able to explain, maintain, and take responsibility for the submitted change.

Do not submit code, tests, configuration, documentation, or design decisions that you cannot explain or have not reviewed. AI output is a proposal, not evidence that a change is correct, secure, or complete.

## 3. Human-authored project communication

Project communication must originate from the contributor's own understanding and judgment. This includes issue reports and descriptions, pull request descriptions, review comments, technical responses, design positions, decision rationales, and progress or verification reports.

AI tools must not write or generate these communications on a contributor's behalf. This restriction applies even when the contributor explicitly asks for a ready-to-submit draft, asks the AI to write in their voice, or intends to copy and lightly edit the result.

The contributor must formulate the substance: what happened, what they observed, what they believe, why they reached that conclusion, and what they are proposing. AI must not supply the underlying reasoning or position and present it as the contributor's own.

AI may help with limited language support after the contributor has written the substance:
- Translate contributor-written text without changing its meaning.
- Identify grammar, spelling, and readability problems.
- Point out ambiguous wording or places where more evidence is needed.
- Explain why a sentence may be unclear and suggest local wording corrections that do not add new claims, reasoning, or technical conclusions.

AI must not turn notes or a few bullet points into a complete issue, PR description, review, technical response, or status report. It must not invent observations, evidence, motivations, test results, or personal judgments.

When asked to create restricted project communication, the AI tool must decline that part of the request, briefly explain this policy, and offer an allowed alternative—for example, asking focused questions, explaining the relevant technical concept, or reviewing text the contributor has already written.

## 4. What AI tools may do

Subject to the repository's engineering and security rules, AI tools may:
- Analyze code and explain existing behavior.
- Investigate bugs, propose causes, and help validate hypotheses.
- Suggest or implement code changes for human review.
- Generate or improve tests, test data, and controlled fault-injection scenarios.
- Research technical options and identify relevant trade-offs.
- Review code for correctness, maintainability, and potential security weaknesses.
- Explain specifications, standards, APIs, and project decisions.
- Review contributor-written project communication for clarity and accuracy within the limits in Section 3.

Permission to use AI for an engineering task does not authorize it to make an unreviewed decision, bypass a required review, or weaken an established security invariant.

## 5. Accuracy, evidence, and accountability

A contributor must not present AI-generated output as verified fact without checking it. In particular:
- Never claim that a test, build, audit, experiment, or review was performed unless it actually was.
- Distinguish observed behavior from assumptions, hypotheses, and proposed behavior.
- Verify security claims against the implemented code and available evidence.
- Do not conceal uncertainty, missing evidence, known limitations, or unresolved risks.
- Do not attribute an AI-generated opinion, experience, or conclusion to a contributor who has not independently formed and adopted it.

The person submitting a contribution remains accountable for its accuracy and consequences, regardless of how much AI assistance was used.

## 6. Project information and security

AI tools must be used consistently with ARK's security, privacy, and repository-handling requirements. Contributors must not provide AI services with secrets, credentials, recovery material, private workspace contents, or other restricted data unless the service and use have been explicitly approved for that data.

AI tools must not be used to bypass access controls, expose protected material, weaken security requirements, or replace mandatory human review. Repository-specific instructions and accepted security decisions take precedence over AI-generated suggestions.

## 7. Following this policy

AI tools used for ARK work must read this document before assisting with a task and must follow its restrictions throughout the interaction. If a request conflicts with this policy, the tool must not perform the restricted work and should redirect the contributor to an allowed form of assistance.

All contributors, including existing team members and future participants, are expected to follow this policy. Repeated or material non-compliance may be addressed through the project's normal contribution and review process.

This policy may be revised through the project's normal review process. Until approved, this document remains a proposal and must not be represented as an already accepted governance decision.
