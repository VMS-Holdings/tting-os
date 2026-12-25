---
name: agent-eval
description: Measures the quality of LLM and agent output (judging conversation logs, before/after comparison, re-running an evaluation set, reviewing disagreements between models, a human review page, backtests on known answers) and says how far each number can be trusted. Use it to score a chatbot or agent, to check for regressions after a prompt, model or tool change, to build an evaluation set, or to check labels a model attached. Not for A/B tests on users, checklist audits, code review, unit tests or app QA.
---

# Agent eval

Measure the quality of LLM and agent output, and say how far each number can be trusted. A verdict a model wrote counts as a number only after it has been compared with a person's verdict or with a known answer. This skill produces the verdicts, the material a person reviews, and the report. It does not review, approve a rubric (`기준표`) or a rule, or deploy in the person's place.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- The scripts and files of this skill are your tools. Run them yourself when you can. Where nothing can be run, do the same count by reading and arithmetic, and say once what stayed unchecked. In what you tell the user to do, do not write as if they had this skill's scripts, its files, the files its steps produce (`verdicts.csv`, `metrics.csv`, a bundle) or the other skills it points to. When they ask for a command, a screen or a tool itself, give it and say that it needs this skill's scripts.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## Tasks

Read the file for the task before starting. Paths are relative to this skill's folder. Each script prints its usage with `--help`.

| Task | Read | Script |
|---|---|---|
| Judge conversation logs that have no answer key: a quality scorecard, or the size of one problem | `references/log-verdicts.md` | |
| Check before deploy whether a change to a prompt, tool, model or parameter fixed its problem and left the rest alone | `references/change-check.md` | `scripts/compare_runs.py` |
| Build the eval set (`평가셋`) for that check, replace tool calls with mock responses (`가짜 응답`), run it, and decide whether the run can be trusted | `references/eval-set.md` | |
| Find a classifier's errors in the cases where models disagree, and fix its rules | `references/disagreement-mining.md`, and `references/review-screen.md` for its screen | `scripts/make_review.py`, `scripts/agreement.py` |
| Build the screen on which a person judges with shortcut keys, and count agreement from its result | `references/review-screen.md` | `scripts/make_review.py`, `scripts/agreement.py` |
| Backtest labels an LLM assigns from each person's records against past people whose answer is known, then use the labels that pass. Also the cost table and paid-query rules for any bulk judging run | `references/label-backtest.md` | `scripts/backtest_bundle.py`, `scripts/backtest_score.py` |

A change check that replays past conversations uses two files: `references/change-check.md` for the procedure, the transitions and the decision, and `references/eval-set.md` for the cases, the mocks and whether a run can be trusted. `scripts/make_review.py` fills `references/review-template.html`; open that template only to change the screen itself.

## Rules for every task

Where a task file sets a different unit or denominator for its own numbers, the task file wins.

### Verdicts a model writes

- Use the verdict values of the task file. Where quality is scored on axes (sizing one problem, checking a change), take 2 to 4 axes and give each `HIGH`, `MEDIUM` or `LOW` with a one-sentence reason. A finer code such as `too_long` goes in front of the reason as `[code]`, not into more labels: three levels are what a person can label again quickly.
- A case that cannot be judged is `사람 확인` ("needs a person"), not a forced pick.
- The reason says in one sentence what went wrong. It links to the record; it does not copy the question or answer text, a person's name or a data value.
- A changed rubric gets a new version.
- When subagents judge, give each the path of its case file, the rubric and the judgment rules. Write the batch files first, 30 to 40 cases each, and run at most 20 at a time. A finished batch is not run again, so after a rate limit the work resumes from the batches that are left.
- Before a run over many batches, run one or two and measure tokens (without and with cache reads) and elapsed time. A subagent's usage is the response usage in its transcript, added once per message. Show what was measured and the estimate for the rest, each number marked `실측` (measured) or `추정` (estimated), and run the rest only after the user chooses all, part or stop. If the run becomes hours of unattended work, its per-scope estimate, stop conditions and resume rule come from `agent-contracts`.

### Human check (`사람 대조`)

Labels from a model or a subagent enter a count only after this check. Until it has run, the report's `판정` line says that no person has checked the verdicts yet, and the counts are not presented as measured quality.

1. Draw 60 cases at random and have a person label them again without seeing the model's labels. Build the screen with `scripts/make_review.py`; its spec is in `references/review-screen.md`.
2. Count agreement per axis with `scripts/agreement.py`. A three-level label with less than 75% agreement is not used: fix the rubric first.
3. Record the person's verdict as the person's even when it equals the model's. That a person looked is the record. Where the two differ, the person's value counts.
4. Then a person reviews every disagreement and every `LOW` when the task sizes a problem, and every case when it checks a change.

Review, approval of a rubric or a rule, and deploy belong to the person. At each of these points hand over the artifact and how to open it, then stop. A person's verdict is never filled in from a model's label, or because models agree with each other. In a label backtest the known answers stand in for this check.

### Never pooled into one number

| What | How it is kept apart | Why |
|---|---|---|
| Sampling methods | Every row carries `sampling`: `blind_random` (drawn at random and labelled by a person first, model output hidden) or `disagreement_mined` (dug out of cases where models disagreed). Overall accuracy and agreement come from `blind_random` rows only. A label on any other axis of a mined case is `disagreement_mined` too, because disagreement is why the case was drawn | A mined sample is skewed and cannot estimate overall accuracy. Use it only to watch for regressions on hard cases |
| Target set (`고칠 묶음`) and regression set (`회귀 묶음`) | Cases meant to be fixed and cases meant to stay the same are counted and reported apart. No combined figure | Combined, the effect of the fix and its side effects land in one number |
| The whole and its segments | Compare per purpose, category and axis. A segment under 5% of the volume stays in | An overall figure has improved while one segment got worse |
| Rubric versions and graders | Write the rubric version and the grading model beside each number. Numbers from different versions or graders are not set side by side | A changed rubric cannot be told from changed quality |
| Before and after the target changed | When the target's prompt or tool set changed substantially, or a deploy or policy revision changed its structure, use only records from after the change | Mixed configurations contaminate the statistic |

### Counts

- Write a rate with its counts: `56% (10/18)`.
- A cell whose denominator is under 4 gets counts only: no rate, no colour, no comparison with the previous period. One case moves such a rate so far that noise reads as improvement or regression. The scripts print these cells without a rate.
- If colour is used, highlight only pass rates under 70% and use green only at 90% or above. Leave the range between uncoloured.
- `사람 확인` and cases outside the judged scope leave the denominator and are counted separately.
- Say for every number whether it is a period total or a daily average. Name a check item as a question ending in 「~했나」, such as `결론을 먼저 말했나` ("did it state the conclusion first?").
- Counts come from a script. A count a subagent reports may be invented: open its output file and compare 3 to 5 rows.

## Ask, or fill in and confirm

Ask for what only the user knows: which problem and why now, the hypothesis and what will change, the call on cases whose expected behaviour is ambiguous, the pass threshold, who reviews and where. Fill in what the material shows and ask only for confirmation: the conditions, counts and distribution of the cases, the draft rubric, the comparison result, the draft report.

## Report

Write the output in the language of the request, Korean by default. Each task file sets its own tables. Every report also carries the trust block below (`어디까지 믿을지`, "how far to trust this"), and the summary table above it where the task file asks for it; the numbers only show the shape.

```markdown
| 갈래 | 판정한 수 | 주 지표 | 값 | 보조 지표 | 사람 확인 |
|---|---|---|---|---|---|
| 원인 파악 | 141 | 실패율 | 22% (31/141) | 확인된 첫 답 해결 48, 추정 해결 52 | 9 |
| 조치 | 58 | 실행 완료율 | 78% (45/58) | 잘못된 대상 6 | 4 |
| 조회와 질문 | 3 | 실패율 | 실패 1 (건수만) | | 0 |

사람 확인 13/215 (6%)

어디까지 믿을지
- 판정: 사람 대조 60건 가운데 사람과 같은 판정 49건, 82% (49/60). 대조하지 않았으면 「사람과 아직 대조하지 않음」
- 표본: 뽑은 방법과 건수. 4건 미만이라 비율을 뺀 칸
- 범위: 판정이 본 것과 보지 못한 것, 뺀 것과 그 수
```

- `갈래` is the segment: a purpose, a category or an axis. `판정한 수` (cases judged) excludes `사람 확인`. The `사람 확인` column holds the verdicts deferred in that segment, and the line under the table gives their share of everything. That share shows how sure the verdicts are. When no verdict was deferred, leave out the column and the line.
- A gap in the evaluation tooling is worked around and listed in a closing section `빈칸` ("gaps"); what the verdicts could not see goes on the `범위` line, not there. When the same gap appears a second time, draft an issue and ask whether to file it. The evaluation does not stop for the tool to be fixed.
