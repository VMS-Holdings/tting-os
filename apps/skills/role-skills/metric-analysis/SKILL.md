---
name: metric-analysis
description: Questions the denominator, entry path, chosen group and measurement changes before a metric is interpreted or a number is claimed, and for A/B tests checks beforehand whether the test can reach a verdict, then decides adoption and stopping separately. Use it for group or before/after comparisons, sudden jumps, sample size and duration, an empty query result that may not mean none, or a number that goes into a report. Not for recurring briefings, evaluating LLM output, incident causes, writing queries only, or building charts and dashboards.
---

Decide whether a number can carry the sentence or decision built on it. Doubt in order: the denominator, where the users came from, whether the group selected itself, whether the measurement changed. Say what is wrong with the number before the conclusion; when one query would settle a doubt, run it or propose it. 「못 잰다」 ("this cannot be measured") is a normal result.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- `scripts/ab_calc.py` and the files of this skill are your tools. Run the script yourself when you can; where nothing can be run, do the same arithmetic by hand with the formulas under "Numbers in prose" and say once what stayed unchecked. In what you tell the user to do, do not write as if they had this skill's script or files. A user who pasted this script's output has the script: another subcommand may be given, with one line on what it computes. When they ask for a command itself, give it and say that it needs this skill's script.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## Tasks

Read the task's file to the end first.

| Task | Read | Run |
|---|---|---|
| Interpret a metric, a group comparison or a before/after; review an analysis before it is reported | `references/interpret.md` | |
| A number stepped, spiked or broke, or moved over 20% against the same weekday last week; a tool's figure disagrees with your own count; data new to you; starting or updating the ledger | `references/measurement-ledger.md`; `references/ledger-template.md` to start a ledger or add a line | |
| Check a 「n% 늘었다」 ("grew n%") sentence before it goes into an article, press release or report | `references/claim-check.md` | |
| Find what the best-performing items have in common | `references/top-bottom.md` | |
| Design or review an A/B experiment; set sample size and duration | `references/experiment-design.md` | `scripts/ab_calc.py mde`, `size` |
| Judge an A/B result: adopt, extend or end | `references/experiment-verdict.md` | `scripts/ab_calc.py ztest` |

`scripts/ab_calc.py` is for rates only, and its notes and the verdict rules assume higher is better: for a lower-is-better metric such as churn, enter the number retained as the conversion. Copy the assumptions it prints (two-sided α=0.05, power 80%) into the report as printed.

## Define the number first

A metric name is not a definition. Before writing a query, or judging a number someone brings, write down the numerator event, the denominator, the unit (what one row is), the period, and the attribution window (how long a conversion is waited for). If you cannot write the denominator, the analysis is not designed yet.

「전환율」 can be entry→submit, submit→success or entry→success, over all rows, attempts or accounts, per event, session or user. Ask which, or report all of them: unstated, values two to three times apart travel under one name.

- Numerator and denominator cover the same period. The later step may run one day longer only when you match, user by user, a later-step event that follows the earlier-step time. When you only count overlap, use the asked period on both sides: visitors over 7 days against entrants to another screen over 8 gave 15,238 where 14,562 was right.
- Say what links two steps: a key of the same flow, an entry marker (a value that records where the user came in), or only user and time. A user-and-time link mixes in flows that entered another way, even with the order checked: a rate of 3.86% by entry marker came out in the 6% range by user and time.

Four defects bend a rate without an error:

| Sign | Cause | Do |
|---|---|---|
| Only the last day or two drop | Users whose attribution window is still open are in the denominator | Keep closed windows only; report the rest as `대기` (pending) |
| Conversion counted "within the same day", or with no time limit | Noon gets 12 hours and 11 p.m. gets one; with no limit, later dates are less complete | A fixed length from first entry, such as 24 hours |
| A wider period, the same numerator | A later-step event or column exists only from some date, so only the denominator grew | Compute from the day after that date |
| Only the last funnel step loses most users | The completion event covers one path: a completion screen some entry paths never show, or one flow when users also finish through another (16.1% recorded, 58% real) | Count completion from server records or the step just before, across every flow that ends in it, per user (sessions drop late conversions), after the click time |

## The measurement ledger

Each data source has a measurement ledger (`측정 결함 장부`): what makes its numbers wrong without an error, written down because such a value cannot be spotted in the result. It has three tables.

- `측정이 바뀐 날`: days the recording or aggregation changed. A before/after across such a day is unusable or needs a correction.
- `세상이 바뀐 날`: days the recording stayed the same but something else changed (a release, a campaign, a policy). Check it before crediting a change to a product improvement.
- `조용히 틀리는 곳`: metrics, events and columns that are silently wrong.

Read the ledger and the data's documented cautions before the query, and check the answer against them line by line before sending it: cautions have been noted and then broken in the same answer. If the period crosses a ledger date, say so above the results. When you find a defect, or explain a step, a spike or a mismatch between two sources, add a line with its evidence (the query, the place in a document), in the columns of `references/ledger-template.md`.

The ledger is a file kept with the data, not part of the answer. Where you work with the data, write the line into its ledger, and if it has none, propose starting one. When the user only brings figures to ask about, leave ledger lines out of the answer and do not mention the ledger unless they ask: name the defect itself, and what stayed unchecked, in their words.

## Empty results and what cannot be measured

- If the question as asked cannot be measured, the answer is 「못 잰다」 and the reason. Do not move to a neighboring question that can be measured: afterwards nobody can say why the analysis was done. Ask before changing the comparison group, the base metric or the unit. For data you cannot see, say so and where it can be seen; do not answer from similar data.
- Before 「못 잰다」, check that no event in the metric was swapped for another. A success event that caught 3% of payers gave 0.48% and the conclusion "this log cannot measure it"; the right value was 13.54%. When a result is more than ten times off a scale you already know (the count of payment records, an earlier answer), recheck the definition and the choice of events first.
- Zero rows are not 「없다」 until the query side is cleared, in this order: (1) the queried period overlaps the subject's period; (2) join keys have the same type and the same ID system on both sides; (3) no filter removed the subject wholesale, down to letter case and whether "no value" is NULL or a string. Estimate how likely a zero is when everything works; if it is tiny, treat it as a data or query fault. A zero counted up to the 18th, for an event that began on the 24th, was once cited as proof that the control group worked.

## Numbers in prose

- A tool does the arithmetic. Compute a rate inside the query and carry the result column as it is (`ROUND(100.0 * 분자 / NULLIF(분모, 0), 2)`); take sample size, MDE (the smallest difference a sample can detect) and z from `scripts/ab_calc.py`. Head arithmetic slips at the second decimal: 2,386 / 55,960 is 4.26%, and an answer carried 4.27%. Round once, at the end. If nothing can be run, compute by hand and say so once. The script's formulas, with `p` the baseline rate and `n` the sample per arm: `MDE = k × √(p(1−p) × (1/n1 + 1/n2))`, `n = 2 × p(1−p) × (k / MDE)²`, `z = (p2 − p1) / √(p̄(1−p̄) × (1/n1 + 1/n2))` where `p̄ = (x1 + x2) / (n1 + n2)`; `k` is 2.80 at two-sided α = 0.05 and 80% power.
- A rate carries its raw numerator and denominator and names the denominator (visitors, people who clicked, flows): the value changes severalfold with it. A multiple such as 「2배」 carries the real counts and the change in the denominator.
- A mean is not given alone. A mean of 8.2 clicks hid a median of 2 and 35% of people with one click: give the median and the share of one-timers.
- Raw values go side by side (`A 1.73% / B 0.31% / 차이 1.42%p`). A conclusion does not rest on a subtraction, correction, normalization or index nobody asked for. To adjust, first check the premise in the data (is the subtracted value constant?) and state it in the answer. A control's share subtracted as a constant gave "14.7 times as efficient"; then two controls turned out 1.5 times apart and the conclusion was withdrawn.
- Except in the experiment tasks, which have their own thresholds, a segment with a denominator under 1,000, or a group of under 10 items, supports no conclusion by itself.
- A part cannot exceed the whole, and unique counts do not add: seven daily-user counts are not weekly users, per-feature users are not total users. Recount the larger unit from user-level rows; add only values that cannot overlap, such as new users counted on their first day. If the text says 「20개」, it shows 20 rows.
- Every figure traces to a row of a query that ran; if not, run it again. A figure in a document is only a baseline to compare with: run the query even when the period and definition match the document's example. A query that was not run is not shown as the query used.

## Fact and guess

- Leave out an explanation you cannot support. When the cause is unknown, write 「원인은 확인하지 못했다」.
- A cause that one query would settle is not left as 「가능성이 높다」: an event registered on one platform only was reported as "the other platform is probably missing" when one split by platform showed it. 「확인하지 못했다」 is for missing permission or data.
- Give the meaning of an event or column in the schema document's own words, not from its name (an event named `clicked` that fires on success; a "last seen" time that is one action's last time). 「확인했다」 is for what you saw in a file or a query result.
- Observational data states association. No causal wording such as 「~해서 늘었다」 or 「~덕분에」; write 「~한 사용자가 ~했다」. Only groups split at random over the same period make an A/B. Stimuli given to the same people in sequence, a before/after around a full rollout, and groups split by an attribute are observational, and no significance is claimed for them.
- When the result makes too smooth a success story, check harder.

## Report shape

Experiment tasks use the shapes in their own files. Every other task reports in this one:

```
질문: <처음 적은 한 줄>
정의: <지표의 정의, 분모, 기간, 집계 단위>

발견
1. 관찰: <데이터가 직접 말하는 것>
   근거 수치: <비율과 분자/분모 원값, 견준 값>
   섞였을 수 있는 것: <이 관찰을 달리 설명할 수 있는 것. 없으면 무엇을 확인해 지웠는지>

이 숫자를 어디까지 믿어도 되는가
- 걸린 것: <측정 결함, 갈리는 정의, 전환을 기다리는 기간이 덜 찬 구간, 적용한 제외 조건>
- 그래서: <어느 쪽으로 얼마나 틀릴 수 있는지, 어디까지는 말해도 되는지>
- 확인하지 못한 것: <못 잰 것과 그 까닭>

다음에 확인할 것: <결과에 따라 답이 바뀌거나 사용자의 다음 일이 기다리는 확인 한 줄. 그런 것이 없으면 이 줄을 뺀다>
```

- One finding for each thing the answer turns on, five at most. Each fills all three parts.
- 「이 숫자를 어디까지 믿어도 되는가」 ("how far this number can be trusted") stays when nothing was caught; then it says what you checked against. It says what the findings mean for the number without retelling them. When something was caught, give direction and size: 「완료 화면 노출 기준이라 완료율이 3분의 1 로 낮게 잡힌다. 서버 기록 기준으로는 27.6% 다」.

Write the output in the language of the request, Korean by default. Labels, section names and verdict values given in Korean are literals and stay as written.
