---
name: pr-workflow
description: Writes a PR body with only what the reviewer needs to decide, hands the change to an independent reviewer that does not know how it was built, sorts the findings, and blocks repeated findings with lint, types, tests and CI. Use it when you open a PR or edit its body, want an unbiased review before publishing, decide which review comments to fix, freeze existing violations and block new ones, or measure whether passing tests really catch defects. Not for reading a diff once to find defects, commit messages, release notes, or a before/after page (asis-tobe).
---

# PR workflow

Three jobs along the life of a pull request: write the PR body, have the change reviewed by a reviewer who was not given the implementation context and judge what comes back, and turn findings that keep recurring into lint, types, tests and CI. This skill does not read a diff once and list defects by itself. It sets up the review and judges findings, wherever they came from.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- The scripts and files of this skill are your tools. Run them yourself when you can. Where nothing can be run, do the same check by reading and arithmetic, and say once what stayed unchecked. In what you tell the user to do, do not write as if they had this skill's scripts, its files, or the files its steps produce. When they ask for a command or a tool itself, give it and say that it needs this skill's scripts.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## What to read

Read the file of the job in full before starting. A row marked ↳ is opened when that step comes up.

| Job | Read | Script |
|---|---|---|
| Write or rewrite a PR body, post or edit it, set a repository's PR template, find text GitHub will render wrongly | `references/pr-body.md` | `scripts/pr_body_lint.py` |
| Have a change reviewed by an independent reviewer; post that review to the PR | `references/independent-review.md` | `scripts/review_gate.py` |
| ↳ write the text the reviewer is given | `references/reviewer-brief.md` | |
| ↳ judge findings and act on them (your reviewer's, a bot's, another person's); prepare replies for review threads. Start here when the request is only this | `references/finding-verdict.md` | |
| ↳ review again after fixes, ask an automated reviewer again, decide when to stop, keep a review running while work goes on | `references/review-rounds.md` | |
| Stop a recurring mistake with a check instead of a sentence in a rules document | `references/guards.md` | |
| ↳ count review history, bypass marks and existing violations | `references/survey.md` | |
| ↳ make local and CI run the same checks; close the ways a check step gets skipped | `references/ci-parity.md` | |
| ↳ freeze existing violations as per-file counts, lower a baseline, move files | `references/baseline.md` | `scripts/baseline.py` |
| ↳ show that a check or test catches what it claims to | `references/break-tests.md` | |
| ↳ show that a PR claiming "no behavior change" changed none | `references/same-behavior.md` | |
| ↳ move conditions written in code comments into tests; cap comment counts | `references/comments-to-tests.md` | |
| ↳ write a test that reads source; ESLint, TypeScript, vitest, npm, bun, ruff, mypy settings | `references/tool-pitfalls.md` | |

Run the scripts as `python3 scripts/<name>.py`; none needs a package.

## Rules for every job

### What blocks a merge

Two things only: the change does not produce the intended result, or it brings new risk to security, data or availability.

- A PR body carries the material for these two judgments and nothing else.
- A finding blocks (`P1`) only when a concrete condition and impact show that shipping this change makes one of the two materially worse. A reviewer's or a bot's label (「BLOCKING」, 「minor」), its wording and its proposed patch are input to evaluate, not a verdict. `P2` waits for the user's decision. `P3` does not block.
- Style, naming and idiom belong to linters and automated review. They are neither body content nor findings.

### From one finding to a guard

1. One finding stands for its class. Fix every remaining place of the same kind inside the change, not only the cited line.
2. A class counted more than once in the review history is a candidate for a guard. A class counted once is dropped.
3. A guard is, in order of preference, a structure or type that makes the mistake impossible, a lint rule, a test. A sentence added to a rules document is not a guard: a rule stays in a document only beside the check that fails when it is broken.
4. A class no check can stop, such as wrong decision logic, is written under 「막지 못하는 것」 (what this cannot block) and stays with review.

### Evidence

- Passing tests do not show that a behavior is protected. Where a review or a guard relies on a test, ask: is there a test that fails when this behavior is removed, inverted or sent back down the old path?
- Evidence belongs to the commit it was produced on. A review counts only for the commit and fingerprint it read. A review of an older commit is a list of leads: find each finding again in the current files before acting on it, and its "no findings" covers nothing committed after it. Counts and break results are written with their commit.
- The session that wrote the code leans toward defending it. A review, and in guard work (`references/guards.md` and the files under it) the re-breaking of conditions and the planted errors, come from a reviewer that took no part in the implementation and was not given its conversation, suspicions or conclusions. The implementer's own tables and reports are things to check again, not evidence. A change that was fixed after a review goes to a new reviewer, which is handed neither the earlier findings nor the fixes chosen; only a review that keeps running while work goes on keeps its reviewer.
- A reviewer does not edit the tree under review. When its job needs a condition broken or an error planted, it works in a temporary copy made for it.
- A gate that did not run is reported as not run. Do not replace it silently with a weaker one: a self-review for an independent review, "tests pass" for a break test, an estimate for a count.

### Who decides

The user decides:

- every write outside the working tree: push, PR, merge, posting a review, issues, repository settings, a run in a test environment. Do one when the user asked for it (a request to open a PR includes the push it needs); otherwise ask first. Nothing is run in production. Replies in review threads are written by a person; prepare their material.
- the scope of a change: whether a `P2` goes into it, a fix that has to grow beyond the original request.
- in guard work also: a change of behavior or policy (retry policy, write order, empty-value handling), a new dev dependency, new CI, a different linter, the baseline mode, a raised baseline number.

Collect such questions and ask once.

Without asking: fix a `P1` and have it reviewed again, report a `P3` and leave it unfixed, drop style comments and classes counted once.

### One shape for PR bodies

Every PR body uses the six sections of `references/pr-body.md`, also a PR that adds a guard. A guard PR places its required content like this:

| A guard PR shows | In section |
|---|---|
| the conclusion, then what this PR does and why | 「해결하려는 문제」 |
| what it cannot block, and any raised baseline number with the reason | 「알려진 위험」 |
| what was confirmed by running (the break table; what was compared for "same behavior" and what differed) and how to test | 「머지 가능 기준」 |

A PR that changes policy after PRs that only moved code opens its body with 「앞 PR 들은 동작을 바꾸지 않고 옮기기만 했고, 이 PR 이 처음으로 정책을 바꾼다」.

## Inputs, language, report

- Inputs, as far as the job needs them: the repository and its rule documents (`CLAUDE.md`, `AGENTS.md`, a review guide), the intent and acceptance criteria of the change, and `gh` access for PRs, review history and required checks. Where `gh` or a permission is missing, ask the user to run or confirm that one thing instead of estimating it.
- Write the output in the language of the request, Korean by default. Text shown in backticks, code blocks or 「 」 is literal: section titles, table columns, verdict values and what the scripts print stay as written. The exception is a PR body, section titles included: it follows the language of the repository's merged PRs (`references/pr-body.md`).
- Quote what a script printed as it printed it (`OK …`, `찾은 곳 N`). What was not run or not checked, with what is needed to check it, is listed once, at the end, in a few lines.
