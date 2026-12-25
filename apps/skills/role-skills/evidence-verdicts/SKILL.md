---
name: evidence-verdicts
description: Judges incidents, alerts, missing search results, deployments, failed verifications, capacity and dead code from metrics, logs and query results, telling none, zero and unknown apart and leaving a verdict open when the evidence is thin. Also use it to grade an audit checklist from answers and evidence, to add an LLM second opinion to rule-based picks, or to answer about something the queried data does not contain. Not for one customer's inquiry, for why a service metric moved, for checking a write you just made, or for code review.
---

# Evidence verdicts

Rule on metrics, logs, query results, statements or records: is this the cause, was there impact, is it normal, may it be deleted, is the requirement met. This fixes how far the evidence in hand reaches and which value a verdict takes when it is short; how to fetch a value is out of scope. Do not fill a value you did not get with an estimate, and do not close a question on a guess.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- `scripts/verdict.py` is your tool: run it yourself when you can. What to do where nothing can be run is under "Numeric verdicts come from the script". In what you tell the user to do, do not write as if they had this skill's script or files. When they ask for a command itself, give it and say that it needs this skill's script.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## Pick one file

Read the one file that matches to the end before judging. If none matches, the rules below still apply. The last column is the `python3 scripts/verdict.py` subcommand that file uses.

| Situation | Read | Script |
|---|---|---|
| An incident alert: was there user impact, how large, when did it start and end | `references/incident-impact.md` | `robust`, `streak` |
| A database CPU, connection or latency alert: which query is the cause, why it restarted, may an index be recommended | `references/db-load-alert.md` | |
| A periodic checkup for slow worsening below the alert thresholds | `references/periodic-checkup.md` | `compare` |
| A data-quality detector or pipeline alert: false positive or not, why a ratio moved, why several failed together, loosening a threshold | `references/data-alert.md` | `robust` |
| An item that should appear is missing from search or recommendation results | `references/missing-result.md` | |
| Watching metrics after a deploy, a config change or a flag release | `references/deploy-watch.md` | |
| A rolling restart of a stateful cluster: may it start, should it stop, is it finished | `references/rolling-restart.md` | `streak` |
| Verifying a change by running it in a real environment: the pass condition, reading a FAIL | `references/e2e-verdict.md` | |
| Resizing CI runners or containers from measured usage | `references/capacity-rightsize.md` | `tier` |
| Whether code, a config key or a rule is dead and may be deleted | `references/dead-code.md` | |
| Scoring an audit, compliance or vendor checklist from interview answers: what counts as evidence, how to ask, a broken interview, late answers, the summary | `references/rubric-judging.md` | |
| An LLM's second opinion on a candidate that a rule picked or dropped | `references/second-opinion.md` | |
| Answering a user from looked-up data: empty fields, cut-off text, zone values, questions outside the data | `references/data-answers.md` | |

## Rules for every verdict

### 1. Say what the evidence holds

Before judging, pair what each piece of evidence holds directly (A) with the conclusion it is easy to jump to (B). State B only with evidence that holds B. Otherwise state A and say where B can be confirmed. The pairing is your own check: do not list the pairs in the answer.

| A: the evidence holds | B: it does not show |
|---|---|
| empty, no rows | zero, absent |
| not confirmed | fine, or not done |
| the check failed | the values disagree |
| absent from the part received | absent |
| in the code, planned, asked, linked | done in operation, in force, answered, read |
| near, exists, listed, true of the zone, said in a few reviews | included, good, paid, true at that point, what users think |
| at the same time | caused it |

### 2. An empty or zero result is one of four states

| State | Meaning | Write |
|---|---|---|
| Zero | Measured, and it is 0 | `0` |
| No sample | Nothing to measure in that window: a quantile that is `nan` with no requests, a job that did not run | `미측정` |
| Query failed | Error, permission, timeout, past retention | `조회 실패 (사유)` |
| Query wrong | A label, column, range or environment is off, or a mixed population was not filtered by kind, so it is empty with no error | Fix the query and measure again |

- Decide the state before reading a result as 0 or as normal. Empty may be read as 0 only for a counter confirmed to have no series until its first event.
- Check that the query succeeded before counting. Mistake: a 401 from an expired login had its body counted and printed as 「할당 실패 0」.
- To catch a wrong query, run it on something the change did not touch that must have a value: if that is empty too, the query is wrong.

### 3. A verdict short of evidence takes the third value

Each situation has closing values and one value for short evidence. Unless every condition of a closing value holds, give the third value, with what was missing and the check that would settle it. It is not a pass.

| Judging | Closing values | Evidence short |
|---|---|---|
| Incident impact | `사용자 영향 확인`, `영향 근거 없음` | `확인 불가` |
| Periodic checkup, deploy watch | `정상`, `이상` | `확인 불가` |
| Data alert | `오탐`, `노운이슈` | `확인 필요` |
| Dead code | `dead`, `live` | `uncertain` |
| Capacity | `상향`, `하향`, `유지` | `제외` (`데이터 부족`, `미측정`, `매핑 불명`); `확인 불가` under 24 hours of observation |
| A yes/no question (「~맞아?」) | `예`, `아니요` | `확인 필요` |
| Rubric item | `충족`, `미충족`, `부분`, `해당 없음` | `미확인` |
| LLM second opinion | `APPROVE`, `REJECT` | `HOLD` |

The rubric values judge one checklist item from what a respondent stated, and the second-opinion values judge a candidate that a rule picked or dropped. The other rows are operational: they judge a system or its code. Use each set only in its own situation, as its file defines it.

- An operational verdict that rests on `미측정` or `조회 실패` takes the third value of its row, or `확인 불가` where no row fits.
- `미확인` is a verdict only for a rubric item; in the operational report it is a field name.
- The `충족` / `미충족` that `verdict.py compare` prints is per numeric condition, not a rubric verdict.

### 4. Rule out the alternatives before a closing answer

A closing answer ends the work, so nobody looks again if it is wrong. Give it only after ruling out its row, and state the scope checked. The situation files add their own (cannot reproduce, not a transient failure).

| Closing answer | Rule out first |
|---|---|
| There is none | Config and spec files outside the implementation code. Search terms with another value name, block name, unit or prefix. A search on the wording of the failure log |
| Nothing changed | Changes made outside the management tool. Config and schema file changes. The empty history of a shallow clone (`--depth=1`). Deploys missed by searching on merge time |
| Recovered | An alert in scope that is still firing. A low value while one fires can be the trough between spikes |
| Found the cause | A reproduction against a healthy control. If the control fails too, there is another cause |
| Works as intended | The owner's confirmation, asked with the rule name and where it is defined |

- One empty search is not "none". Short of full coverage, write 「확인한 범위에서는 보이지 않는다 (범위: 경로와 검색어)」. When the user replies 「있을 텐데?」, doubt the search scope first and widen it.
- Answer change history only from a query: a model can invent commit IDs, PR numbers, dates and paths. Run `git log -- <path>` over the config and schema files the component reads too, and state the period and scope queried.

## Rules for reading measurements

- Suspect the measuring side first. When a value moves a lot, check before blaming the subject: collection (other metrics of the same source dropped or emptied with it), which of a ratio's numerator and denominator moved, a value clipped at a limit (CPU at its limit does not show the need), a wrong pass condition behind a FAIL. Why a detector fired and whether the data really changed are two questions: answer each.
- Under saturation everything slows together. Work volume (calls, work per call) unchanged and only slower: a victim. Volume grew, or newly appeared: a cause candidate.
- A trace left at the same moment can be a result: error logs at restart time were left by the restart.
- Overlap in time is an observation (「시점이 겹친다」). Name a change the cause only after checking at file level that it touched the field or scope in question, and tell planned changes from finished ones.
- A past analysis is not evidence now: without a value measured this time it goes under `미확인`, not `근거`. A state written in a change history is the state then; query the current one.
- The situation file sets the baseline. Without one: for a change with a known time, the 1 to 2 hours ending 5 minutes before it (the same time yesterday is secondary); for an alert with no known change time, the previous window plus the same time yesterday and 6 days ago, because the previous window may already be elevated. Put the baseline values in the first report, with the dates actually queried: without them 「늘었다」 has no basis.
- Times, limits and counts come only from a query.

### Numeric verdicts come from the script

Do no threshold arithmetic in your head. If the query expression yields the verdict, copy its result. With only values in hand, run `python3 scripts/verdict.py <command>` and copy its `판정:` line as printed. If nothing can be run, write out each condition with its numbers before the verdict. Mistake: against "2x or more and 0.5 s or more", 0.395 s was called over and 1.75x was called 2x.

| Command | Gives |
|---|---|
| `compare --now 0.395 --base 0.19 --ratio 2 --value 0.5` | Whether the ratio, size and difference conditions against a baseline all hold. `--down` for a decrease, `--delta` for a floor on the difference |
| `streak --line 0.8 --need 2 0.5 0.9 - 0.95 1.1` | Runs of consecutive buckets over the line. `--below` for under it |
| `robust --obs 82 100 104 98 110 96 102 99 105` | Median, MAD, robust z, % against the median and the deviation line of the baseline values |
| `tier --tiers 1:4,4:16,8:32 --current 8 --cpu-peak 3.1 --mem-peak 9 --hours 24` | The smallest resource tier that fits the measured peaks |

- A ratio threshold carries a floor on size or difference: near a baseline of 0 the ratio has no bound. Mistake: 0 seven days ago and 91 per hour now was called a new anomaly on the ratio alone.
- Pass `-` for a missing value; a verdict that needs it prints `확인 불가` (`tier` with no memory peak: `제외`). In `streak`, `-` is a bucket with no sample: it breaks the run and is reported as `미측정`. A bucket whose query failed is not `-`: query again, and if it is still missing the verdict is `확인 불가`.

## Inputs, language, report

- Get the subject and one reference time: when the alert fired, or when the change reached production, not "now". Fix it once and use it in every query window, table and report; a new "now" per query leaves gaps between windows.
- Get the measurements. If you cannot query, have a person read them out.
- Write the output in the language of the request, Korean by default. Verdict values, field labels and the phrases in backticks or 「 」 stay as written.

An operational answer has these four fields; a situation file may add more. The rubric, second-opinion and data-answer files fix their own shape.

```
판정: <값 하나>
근거: <주장마다 측정값이나 링크>
미확인: <확인하지 못한 것과 까닭>
다음 확인: <누가 무엇을 보면 판정이 정해지는지>
```

- Wording is no stronger than what was checked. An unconfirmed outside cause is one line: 「~일 가능성, 확인 필요 (확인할 곳: …)」.
- Do not leave for 「다음 확인」 what one query answers.
- After the cause, add one line on what is affected now and how urgent it is.
- For a yes/no question the `판정` line comes first, with `예`, `아니요` or `확인 필요` as its value, then the evidence.
- When the owner corrects a fact, withdraw the whole diagnosis built on it and rebuild from the corrected fact.
