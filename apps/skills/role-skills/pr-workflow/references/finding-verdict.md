# Judging findings

Two readers use this file. The agent that received findings (from its own reviewer, a bot or another person) judges each one and acts on it. An independent reviewer rates its own findings with "What counts as a finding", "The three axes", "Easy to get wrong" and "Tests", and changes nothing.

## Which commit the review read

Settle this before reading the findings.

- Your own reviewer's result: `python3 scripts/review_gate.py check result.json`.
- A bot's or another person's review: compare the commit recorded on the review (`commit_id` in `pulls/<number>/reviews`, not the one on an inline comment) with the current head of the PR. When inline comments are read back after the code changed, `line` is null; find the place by `original_line`.

A review of an older commit is stale; "Evidence" in `SKILL.md` says what it is still good for. Say for each finding whether it is still there in the current files. The current head still needs a review that read it (`references/independent-review.md`, from step 1).

## What counts as a finding

Only a defect with grounds is judged. A finding needs the concrete condition under which the problem occurs and the impact it has. An assumption with no path that actually executes is not a finding.

Before editing anything, confirm in the code, for each finding, that a contract is violated or a failure reproduces and that the impact is material. Then rate three axes, each on its own.

## The three axes

| Axis | Values | Question |
|---|---|---|
| `귀속` (attribution) | `introduced-or-worsened`, `related-pre-existing`, `unrelated-pre-existing` | did this change create it or make it worse |
| `우선순위` (priority) | `P1`, `P2`, `P3` | impact, realistic likelihood and reach, recoverability |
| `수정 범위` (fix scope) | `local-fix`, `broad-fix` | narrow and inside the current scope, or does it need restructuring or a wider scope |

The values stay as written in the reviewer's result JSON: `scripts/review_gate.py` checks them and turns them into the posted review. An answer to the user says in words what each verdict means for them (whether it blocks the merge, whether they have to decide, whether this change caused it) and shows a value only next to that meaning.

The axes are kept apart so that an easy fix does not inflate the severity and a broad fix does not hide a severe impact. Fix scope serves planning only and never moves the priority.

A finding without enough grounds gets no priority. Keep it as a question or as 「검증하지 못한 가정」 (unverified assumption), with what would settle it.

### Attribution

| Value | Meaning | Handling |
|---|---|---|
| `introduced-or-worsened` | this change created it or made it materially worse | findings that get a priority usually carry this value |
| `related-pre-existing` | it was there before and touches this change | report it separately only when the changed path materially exposes the problem or relies on it |
| `unrelated-pre-existing` | it was there before and has nothing to do with this change | drop it. If it is a serious risk to security, privacy or stored data, tell the user separately |

Block only when shipping the change makes the risk materially larger.

### Priority

| Value | What falls under it | Handling |
|---|---|---|
| `P1` | a major regression; a failure of security, authorization or privacy; loss or corruption of stored data; failure of a main or frequently used flow; a crash, an outage, broken compatibility; a severe and realistic regression in throughput, latency or resources; a mismatch with an authoritative source for an API, security or operations that is likely to cause wrong behavior or follow-on defects | blocks. Fix it and have it reviewed again |
| `P2` | a real defect with medium impact or a meaningful frequency; a maintainability, reliability or performance problem worth fixing but safe to defer | the user decides. Collect every `P2` and ask once whether it goes into this change, each with its impact, fix scope and a recommendation. Once deferred, or once the chosen fixes are done, it no longer blocks |
| `P3` | an edge case with low expected harm; a small mismatch in display or contract with no known material impact on a consumer; a low-impact related pre-existing problem; a low-impact structural problem that fits a broad follow-up | does not block. Report it briefly when it is worth acting on; it is not fixed by default |

- A regression that is trivial on its face, or whose impact is negligible, is not `P1`.
- A low cost of fixing does not make something `P2`.

## Easy to get wrong

- **Data that disappears.** Separate the loss of stored or committed data from the loss of screen state that was never saved. The second is rated by realistic frequency, the amount of work lost, recoverability and the flow affected. Unsaved state that is lost only on rare or non-standard input is usually `P3`, unless there are grounds that the input is common or that the lost work is large and cannot be recovered.
- **A mismatch with a document.** Rate it by the authority of the document and the consequence to expect, not by the mismatch itself.
- **A missing or weak test.** It takes the priority of the behavior it fails to protect. The absence of a test alone is neither `P1` nor `P2`.
- **A question, an uncertain hypothesis, a style preference, a speculative refactoring proposal.** No priority.

## Tests

For each important new branch or contract, ask: is there a test that fails when this behavior is removed, inverted or sent back down the old path? When every test passes but none depends on the behavior, the tests are no grounds for that branch. A test too blunt to catch a realistic regression is a coverage finding, and its priority follows the behavior left unprotected. For a new flag or a shared default, look for tests that ran it in both directions.

## Accepting "no findings"

It is a conclusion only when the main paths that were checked and the failure boundaries are listed.

With several reviewers, put their grounds together before accepting. Each acceptance criterion, repository invariant, high-risk state range, shared consumer and output that crosses a boundary needs a reviewer who covered it and concrete grounds. For a refactoring or a newly shared component, every before-and-after difference in a consumer that the acceptance criteria did not ask for has to be resolved; while an unexplained change in behavior remains, a before-and-after table is not grounds. Where an item has no grounds, run a new independent review aimed at that item alone, or inspect it yourself, before going on. Reviewers agreeing does not fill a place they all missed.

## Choosing the fix

- Do not restructure in order to pass review. For a fix that is not simple, compare the minimal fix with deferring. Keep the original design and scope unless correctness needs a larger change or the user approved one.
- Before choosing, trace the cause from the original request and acceptance criteria to the defect. If the defect exists only in behavior that was added in response to an earlier review, that behavior is not a settled requirement. Compare taking the earlier change out with adding a guard, an abstraction or exception handling. Without grounds that the earlier change is needed for the original request, recommend taking it out first: the final diff and the number of state branches are smaller.
- When a review fix produces a new second-order finding, stop before stacking a fix on a fix. Compare the current diff with the minimal diff of implementing the original request from scratch. Name the earlier change that created the new problem, and add no code or test that only protects behavior about to be removed. Behavior is not kept because it was added during review.
- Before calling an earlier finding resolved, look at its whole class: sibling inputs, callers, lifecycle stages, encodings or state transitions that mean the same. If the next review still finds the class, say that the sweep was incomplete and rate it by its real impact.

## Applying the fix

- Do not fix only the cited line. Read the whole line and paragraph again, then search the same file and the whole diff for what is left of the same kind. One line once held two stale statements; only the end of the sentence was flagged and fixed, the next review caught the front, and a round was lost.
- For a defect on a trust boundary (authorization bypass, identity propagation, data exposure, a destructive action, loss of a one-time secret), go through sibling paths, other field names, nested and stored forms, related callers, tests and documents, and fix the whole class inside the scope.
- Fix the review's findings and what you found yourself as one batch, then run tests and lint. Count them apart in the report: 「리뷰 지적 N건 / 추가 발견 M건」.
- When code changed, the new target is reviewed again (`references/independent-review.md`, from step 1) before an automated reviewer is asked again. That request is made once, when nothing more will be pushed in the round (`references/review-rounds.md`).

## Replies on the PR

A reply in a review thread is written by a person. The agent prepares its material: grounds, measured results, code locations. For a finding that was applied, the reply states the result after the fix was made, verified and pushed. For one that was not, it states the decision and the reason. A thread is not left unanswered because the code did not change.

## Report

Each finding is reported with its verdict and the condition and impact that were confirmed, or what is still to confirm. Keep these groups apart:

1. `P1`, each with what was done about it.
2. `P2`, the list the user has to decide.
3. `P3` worth knowing.
4. 「검증하지 못한 가정」, each with what would settle it.
5. What was dropped (no grounds, style, unrelated pre-existing) and why, so that the thread can still be answered with the decision and the reason.
