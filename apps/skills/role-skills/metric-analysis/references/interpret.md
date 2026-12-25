# Interpreting a metric

For a metric, a comparison between groups, a before/after, or an analysis that is about to be reported. SKILL.md holds the rules on definitions, empty results, numbers, wording and the report shape. This file holds the order of work, the questions, and the traps the questions lead to.

## Order

1. Write the question in one line and answer that question to the end.
   - A request with a comparison built in, such as 「X 를 쓴 사람의 재방문율을 뽑아 줘」: before pulling the numbers, ask what conclusion the comparison is for, and say up front that the gap may come from who chose X. Numbers handed over without this are used as the conclusion.
2. Before the query, write the unit, the denominator, the period and what links two steps, and read the ledger (SKILL.md, "Define the number first" and "The measurement ledger").
3. When the result is in, ask the three questions below. If the number moved, ask the fourth.
4. Redo the arithmetic and check every figure against "Numbers in prose" in SKILL.md.
5. Report in the shape under "Report shape" in SKILL.md.

When the user brings a number that already exists, steps 1 and 2 become: retrace that number's question, unit, denominator and period, and write them down.

## Questions

Ask the first three of any metric, comparison or conclusion.

1. What is the denominator?
   - What is one row, and who is in the denominator? Did the denominator change during the period? When a rate moved, settle first whether the numerator or the denominator moved it.
   - Does the conclusion change when the unit is cut differently?
   - Traps: `구성 변화`, `구성비 이동`, `도달과 강도`.
2. Where did these users come from?
   - Of the active users, how many came by themselves, and how many were caught by one tap on something shown on the first screen?
   - Is a return visit a return to this feature, or someone who opens the app anyway being shown it again?
   - Did the mix of entry paths change during the period (a new exposure slot, a new notification)?
   - Traps: `기능 단위 집계`, `도달과 강도`.
3. Is this a selected group?
   - Did X make these users good, or did good users choose X?
   - Were the two groups already different before the treatment? Comparing their level and trend at a time before it is the minimum defence.
   - Does the conclusion hold inside each segment?
   - Traps: `고른 집단`, `합치면 뒤집힘`, `살아남은 것만 봄`, `천장과 출발 수준`.
4. Did the measurement change? Ask this only when the number moved, as the task table in SKILL.md defines it. `references/measurement-ledger.md` holds the order in which the causes are cleared.

## What you hear, and what to suspect

| What you hear | Trap | Check first |
|---|---|---|
| 「이 기능을 쓴 사람은 재방문율이 높아요」 | `고른 집단` | The same metric for both groups at a time before they used it |
| 「개편한 뒤 지표가 2배가 됐어요」 | `구성 변화`, an outside event (`references/measurement-ledger.md`) | Subjects present both before and after, compared with each other, and the real counts |
| 「전체로는 늘었어요」, 「전체로는 줄었어요」 | `합치면 뒤집힘`, `구성비 이동` | Values per segment, and a common weighting |
| 「많이 쓰는 사람들은 여전히 건강해요」 | `살아남은 것만 봄` | What became of a group fixed at a past date |
| 「우리 기능의 월 사용자가 ○○만이에요」 | `기능 단위 집계` | Entries split into self-directed and shown in passing |
| 「이 세그먼트만 유지율이 낮아요」 | `천장과 출발 수준` | A comparison at matched starting levels |
| 「지표가 갑자기 뛰었어요」, 「꺼졌어요」 | A measurement change | Ledger dates and two independent sources (`references/measurement-ledger.md`) |
| 「○○가 n% 늘었다고 쓸게요」 | A few subjects, a release step, a yearly repeat | A split by day and by subject, set against the release calendar (`references/claim-check.md`) |
| 「목표 지표가 좋아지고 있어요」 | `목표가 된 지표` | A direct measurement of the purpose the metric stood for |

## Traps

A signal is a shape you can see in how the analysis was set up or in its result. Checks are listed cheapest first. In the report, say in plain words what the trap does to this number; if you name it, use the Korean name.

### Selected group: `고른 집단` (selection bias)

Signals
- The comparison groups were split by something users did (used it, did not use it).
- Nobody looked at the metric before the treatment.
- The effect is about the same size in every segment. Real effects usually differ by segment.
- The effect does not depend on how much the feature was used. If one-time users and daily users show the same gap, the gap says they were active enough to get as far as the feature.

Checks
1. Compare the two groups over a period before the treatment. A gap already there is the lower bound of the selected-group share.
2. Add a metric the treatment cannot affect. If that moved too, the difference is a selected-group difference.
3. Put several features side by side. Users of any feature return more than non-users. Only the part above this common gap is a candidate effect.
4. See whether the gap survives matching on usage.
5. Pair users with the same level and trend before the treatment and compare their before/after change, or hand the question to an experiment. If the verdict flips each time the control variables change, write that observation cannot settle it.

A difference found by observation only decides what to test first. It does not go on a scorecard.

### Reversal when pooled: `합치면 뒤집힘` (Simpson's paradox)

Signals
- The overall conclusion and the per-segment conclusions differ.
- The groups compared differ a lot in composition (usage level, age, region).

Checks
1. Split every important comparison by segment at least once.
2. When comparing groups, apply one composition to all of them (a common weighting). Weighting each group by its own composition flips the ranking when one group is concentrated in the cell at the upper limit.
3. When the overall and the per-segment conclusions differ, say which unit fits the question and report both.

### Survivors only: `살아남은 것만 봄` (survivorship bias)

Signals
- The segment condition is a state at measurement time (「지금 활성인 사용자 가운데」, 「그날 많이 쓴 사용자 가운데」).
- The subject is churn or cancellation, but the sample condition assumes the user is still there.

Checks
1. Fix the state condition at a past date and follow the group forward: take the heavy users of date B, then read their retention and tier movement at B+90 days.
2. Separate stock metrics (the quality of whoever is left now) from flow metrics (inflow, churn, movement), starting with their names. "The metric of users who were heavy that day" measures only those who survived and were heavy that day too. Those who left fall out of the condition, so churn never shows in it.
3. A conclusion of "healthy" carries the churn rate and the retention of a fixed cohort.

### Composition change: `구성 변화` (stock and flow)

Signals
- A rate moved sharply right after a policy, a limit or a redesign.
- The same policy affects both the numerator and the denominator.
- The mean rose while the number of subjects changed a lot.

Checks
1. Plot numerator and denominator separately as real counts: bars for the counts, a line for the rate on top. A 100% stacked bar hides the change in counts.
2. Recompute on subjects present both before and after. If that disagrees with the overall result, the composition changed.

Example: an online bookstore capped review posting at five a day, and views per review doubled. Three things overlapped. Fewer reviews raised the quotient by arithmetic. Prolific low-quality writers hit the cap and shrank in the sample. For the same writers before and after, views per review had not changed.

### Ceiling and starting level: `천장과 출발 수준`

Signals
- The outcome metric piles up at its upper limit (a large share at the maximum).
- The effect is zero only in the heavy-use segment.

Checks
1. Plot the distribution of the outcome metric first and look for the pile-up.
2. Read the effect separately by starting level. Gains are normally larger from a lower start, so a comparison across segments with unmatched starting levels cannot be used.
3. Measure a group at the ceiling by retention, not by gain.

### Feature-level counting: `기능 단위 집계`

Signals
- The metric is reported per feature only.
- Growth in users has never been split by entry path.
- Per-feature user counts sum far above total users and nobody examined the overlap.

Checks
1. Attach to the feature's metric the split between self-directed entries (search, direct entry) and entries shown in passing (a tap on something on the first screen, a hop from another screen).
2. Turn "users grew" into "who started coming (which path, which signup period)". Most of the growth can come from a new exposure slot while behavior in the old slots stays the same: the feature's user count grew because its share of first-screen exposure grew.
3. When reading return visits, separate a return to this feature from a return to the app followed by another exposure. To claim the first, narrow to self-directed return visits.

### Mix shift: `구성비 이동`

Signals
- A mean or a share drifts slowly over a long time.
- The denominator or the segment mix changed a lot over the same time.
- Many new users arrived in that period.

Checks
1. Write the total as the sum of segment share × segment value. Compute it once with only the shares changed and once with only the values changed, and split the movement between the two.
2. Put real counts next to a share.
3. In a period of heavy new-user inflow, plot the trend for a fixed set of existing users next to it.

Example: the worry "the share of heavy users is falling" was an event in the denominator. Light users grew a lot and diluted the share; the number of heavy users had not changed.

### A metric that became a target: `목표가 된 지표` (Goodhart's law)

This one matters when a target is being set more than when a result is reported.

Signals
- The metric is tied to evaluation or reward.
- The metric improves and the metrics after it (completed purchases, quality of return visits) do not move.
- The improvement is concentrated in one group far beyond its size.

Checks
1. Pair the target metric with one that reveals contamination: read-to-the-end rate for posts created, active rate for accounts.
2. Measure directly, at intervals, the purpose the metric stood for.
3. When the metric improved suddenly, take apart the group that contributed most and filter out abuse and mechanical behavior. About half of one surge in posts came from abusive accounts.
4. When defining a metric, write down the uses it is not for. A metric that catches the same outcome through several paths is not summed and called growth. A diagnostic signal is not made an organization's target: once it is, return visits manufactured by notifications and rewards get mixed in.

### Reach and intensity: `도달과 강도`

Signals
- The ranking uses a single total or a single growth rate.
- Small features are dismissed together as "no contribution".

Checks
1. Split into two axes: reach (how many people it happens to) and intensity (how much effect per occurrence).
2. Put the added count next to a growth rate, and the penetration rate next to a total. A multiple such as 「사용자 +476%」 comes from a small denominator; ranked by added count, the order changes.
3. Say which axis fits the decision: "where does today's volume come from" reads the total, "what should we grow" reads intensity.

Example: a feature that nearly read as "no effect" because its total contribution was close to zero had narrow reach and top-tier intensity. A feature whose exposure and reach grew fast had bottom-tier intensity per user.
