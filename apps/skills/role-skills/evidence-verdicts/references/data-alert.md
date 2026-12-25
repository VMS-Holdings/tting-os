# Data alert: false positives, ratio metrics, failures that came together

For alerts from data-quality detectors, rule checks and data pipeline jobs. The owner must be able to decide from the report alone whether to act and how.

## Sort the alert first

| Kind | The alert body has | Go to |
|---|---|---|
| A metric value changed | Metric, scope, period, amount of change. No failed component | "Detectors and rule checks"; for a ratio, "Ratio metrics" |
| A job or component failed | Component name and failure log | "A job failed" |

Treating a metric-value alert as a component failure and matching it against a list of failure causes misses every time and leaves you guessing with no hypothesis.

## Detectors and rule checks

### Verdict values

| Verdict | Meaning | Evidence it needs |
|---|---|---|
| `오탐` (false positive) | The data is fine and the detection was oversensitive. May be closed | Where the detection was oversensitive: a measured value inside the usual range, or evidence that the detection was off even though something changed |
| `노운이슈` (known issue) | The cause is already on record. Close with the record link | The record link |
| `확인 필요` (needs a look) | A person has to look | Measured values that support the cause candidate, where the cause narrows to (entity, upstream table, job), the next check |

- Use only these three labels.
- Pick a closing value (`오탐`, `노운이슈`) only with all of its evidence. When in doubt it is `확인 필요`. With no measurement at all, do not pick a closing value.
- Only records count as evidence for `노운이슈`: a timeline event, the resolution note of an earlier alert, an incident record. An analysis reply in a chat thread, written by a bot or a person, is not a record, and its conclusion is not borrowed as evidence. If you cannot show a link, say so.
- If you inherit a first verdict from someone else, measure with it as the starting point. If the measurement disagrees, leave that verdict as it is and put the conflicting evidence in the report.
- The note left on closing has the form `<판정>: <원인 한 줄>`. At the next alert this note is the record for `노운이슈`.

### Materials only raise hypotheses

Past firings, resolution notes and trend charts are material for reading the measurement. Do not close on them alone.

### Measure

1. Reproduce. Re-run the detector's query over the firing window unchanged and compare with the detected value. If they differ, first find out whether late-arriving data, or a difference in time zone or aggregation window, explains it. This value is the anchor of every later comparison.
   - The value is back in its usual range now: evidence for 「적재 지연 후 도착」 (arrived after a load delay).
   - A decrease that is still low or near 0: before any breakdown, measure the partitions and row counts of the target table and its upstream tables.
2. Usual level. From the values at the same weekday and time over the last 8 weeks, get the median, MAD, robust z and the % against the median of the last 4 weeks. `python3 scripts/verdict.py robust --obs <observed> <the 8 weekly values, most recent first>` prints them all. Also get the values of the equally long windows right before and right after the firing window. If the baseline is small (tens per hour), also state whether the difference is within Poisson variation (√baseline): the 「포아송 폭」 line of the output gives it.
3. Break down. Split the same query along one entity axis and count users as well. Compare with the same weekday and time over the last 4 weeks or more. A comparison with a single point in time is not evidence.
   - Choose the axis in this order: the unit the content belongs to (category, screen, shop), the user, and, if a deploy is suspected, platform and app version. If the chosen axis is mostly NULL, switch to another and say so.
   - If the share of the top few grew beyond usual, it is concentrated. If the whole axis moved by the same ratio, it is spread.
4. One step further. Concentrated: dig into that entity (top users, repeats on the same target, start time). Spread: measure common inflow factors (push send volume, deploy and experiment times, share per entry path).

- A step you could not do is not skipped: it goes under `미확인` with the reason.
- Always check which other alerts fired together. Several tables or detectors firing together points upstream or to infrastructure. If the list does not show them all, write 「외 N건」.
- The only queries to hold back are those that re-measure the same thing. Do not spare a query that opens a new axis or a new hypothesis. Past 10 queries on one alert, wrap up with the facts confirmed and the hypotheses left.

### Split the evidence into two questions

- Did the data really change? Answer with the reproduced value, the breakdown (where, who) and the inflow factors.
- Why did the detector fire? Answer with how far and on which side the observation left the band or threshold, whether the forecast extrapolated from the trend was off, and whether it is near the boundary.

The verdict is read from the second question. Even when a decrease was real, if the detector fired because the band extrapolated the trend wrongly, that is evidence toward `오탐`.

- Look first at which side was crossed. If the metric fell but crossed the upper side of the band, the forecast extrapolated a falling trend too steeply: evidence that the detection was off, apart from any change in the data.
- Just outside the boundary: state the distance.
- "The same detector fired repeatedly of late and no person closed any of them" is supporting evidence only.
- Attach a measured value or a link to every claim. Not 「줄었다」 but 「20시 5,400건. 같은 요일 같은 시각 4주 중앙값 6,000건 대비 −10%」.
- Write observations: 「푸시 발송 감소와 시점이 겹친다」 is an observation, 「~때문에 발생」 is an assertion.

### From observation to cause candidate

| Observation | Cause candidate |
|---|---|
| A decrease. A partition is missing or the row count dropped sharply, and it is still low when measured again | `적재 누락` |
| A decrease. Normal when measured again | 「적재 지연」. Give the re-measured value as evidence |
| An upstream table was late or failed. Several alerts on the same upstream fired together | `상류 적재 지연·장애` |
| An increase close to exactly 2x that persists over several points in time | `중복 적재` |
| The time of a change to the detector or query, or of an upstream schema change, matches the start of the change | `정의·스키마 변경` |
| Loading is normal. One entity's share surged and the user count is at its usual level | `실제 행동 변화 (국지)` |
| Loading is normal. Spread evenly over the axis, and matching send volume, a deploy or an experiment in time | `실제 행동 변화 (전역)` |
| A key step among reproduce, break down and upstream check could not be done | `재료 부족` |

- An increase at a single point that was back to usual at the next time: write 「한 점만 튐」 with the values before and after.
- Write decreases conservatively. A decrease is likely a loading problem, so without the direct evidence of a normal re-measured value do not write 「정상」.

### Rule checks

- State how far the observation is from the threshold, as a size and as a %. Slightly off and far off are different evidence.
- A failure that is a query execution error is a problem of the check itself: look toward `정의·스키마 변경`.
- Arrival-time check. If the data has arrived when measured again, write 「지연 후 도착. 도착 시각 HH:MM, 기준 대비 +N분」. Compare with the usual arrival time on the same weekday (「평소 03:10 ± 15분, 오늘 05:40」), and check whether it is a day when arrival normally differs, such as a holiday or a month-end batch.
- Row-count check. If the re-measured value passes, write 「분석 시점 재측정 통과, 일시적」. If the same partition upstream shrank too, it is upstream; if only the target shrank, it is the loading logic of the target table.
- Null-ratio check. Give the total row count as well: with a small denominator the ratio jumps easily. A join target that loads late makes the join result null, so look at the source of that column too.
- Schema check. State exactly which columns differ from the expectation (added, removed, type changed). Whether it was intended is left to the change record and the owner's confirmation; do not write that it was intended without evidence.

### Report

The field order is the same for every verdict.

```
판정: <오탐 | 노운이슈 | 확인 필요>
원인 후보: <확인 필요일 때만>
데이터 변화
- <재현값, 분해 결과, 유입 요인. 측정값과 함께>
발동 이유
- <밴드나 문턱 대비 위치, 예측이 어긋났는지, 경계 근처인지>
미확인
- <하지 못한 단계>: <까닭>   (있을 때만)
다음 확인
- <누가, 무엇으로, 무엇을>   (확인 필요일 때만)
영향
- <하류 범위, 또는 하류 영향 없음>
```

Do not print query text; say in words what was queried.

## Ratio metrics: numerator and denominator

A missing-value rate is the missing count divided by the count aggregated. With no change at all in the quality of the values (the numerator), a change in what is aggregated (the denominator) moves the ratio anywhere from 0% to 100%. Skipping this distinction reads normal behaviour as a data incident. Raise hypotheses on both sides.

The denominator changed. It may not be a real anomaly, so rule these out first.

| Hypothesis | Signal | Check |
|---|---|---|
| The value is empty by design in that scope: it is loaded only for some kinds of entity, and the entities that appear in that scope are not among them | One scope at 100%, the others at their usual level | Compare the load-target definition with the list of values that scope requests |
| Calls did not exist and then began | From "no data" straight to 100%, with call volume going from 0 to N at the same moment | The call-volume series of that call path |
| Calls stopped, or the traffic mix changed | A sharp change in the ratio together with a sharp drop in the denominator count | Denominator counts per scope |
| The sample is small | Round values such as 100% or 0% | Counts instead of the ratio |
| A new scope entered the aggregation (an experiment, a new screen) | The metric for that scope is itself new | When the experiment or screen was turned on |

The numerator changed. This is a real anomaly.

| Hypothesis | Signal | Check |
|---|---|---|
| The loading job stopped or is late | Worse in every scope at once, denominator unchanged | Whether the loading job succeeded |
| A source field disappeared or the schema changed | One field only, matching a deploy time | The actual commit and the spec file |
| A TTL expired, or "none" got stuck in a cache | Slow worsening, a specific key range | Compare individual entities |
| Newly created entities are not loaded yet | Missing only on new entities | Entity creation times against the distribution of missing values |

Order:

1. Narrow the scope the alert points to: which value, which metric, which scope and call path, which period, taken from the alert body as written. An alert on one scope, not a global one, raises the weight of the denominator hypotheses a lot.
2. Look at the denominator: the aggregated count and the call-volume series for the same period.
3. Compare with other scopes. Worse globally points to the numerator; worse in one scope only points to the denominator.
4. If the denominator side cannot be ruled out, do not conclude that it is an anomaly. Raise "this value may not be a load target in this scope" as a hypothesis and name the files and metrics to check.
5. If the denominator side is confirmed, the served values are fine. The action is to correct the aggregation scope or the alert scope. Loosening the alert threshold so that it fires less is not the default action.

To answer "can a change in call volume alone fire this alert", check the denominator definition of that alert. If you could not, limit the answer: 「그 메커니즘이면 가능하다. 알림 정의 확인 필요」.

The report has `지표 요약`, `분모 확인`, `가설 (우선순위순)`, `다른 범위 대조`, `영향도`. If the denominator was not checked, write `확인 필요` under `분모 확인`.

## A job failed

### State the impact too

What the owner decides first is whether to act now.

1. Where on the serving path is the failed step? A pipeline usually runs generate, post-process, validate, deploy. A failure before deploy or restart means the new output was not applied, and the last successful output is probably still being served.
2. "Serving stopped" and "the output was not refreshed (staleness)" are different grades. The second usually clears with the re-run of the next cycle.
3. If refresh failures go on for days, say from when that becomes a problem.
4. Close with the urgency in one line, for example 「장애 아님. 이전 산출물이 계속 서빙된다. 재실행으로 해소, 되풀이되면 올린다.」

How to check:

- Whether the failed component comes before the deploy step is read from the actual dependency order in the pipeline definition file. Do not guess the order from component names.
- Check whether the serving output "keeps the last successful version" or "is overwritten or emptied every cycle". The first means no impact, the second means impact.
- If you could not check, limit the answer: 「영향은 배포 단계의 위치에 따라 달라진다. 확인 필요」, with the file to look at.

### Cause hypotheses

- Do not end with "please check the logs" and no hypothesis. Give hypotheses together with the material still needed.
- Do not conclude from a truncated log (a limit such as the last 150 lines); ask for the missing part.
- A component name that is missing from a known list is not evidence that "it is not that pattern". Match by where it failed: a failure after processing logs (rows read, progress) were written points to the input data or the store being written to; a failure with no processing log at all points to the runtime environment.
- A distributed job that failed while starting its workers can fail with sound code and data. Raise quota exhaustion as the first hypothesis. The log often says only "worker startup failed" and never the word quota. Until quota usage is checked it stays a hypothesis, written with what would confirm it. A resource stock-out and a quota limit look almost the same, so list both.
- The control is another job on the same machine type. If that job succeeded, it is strong evidence of a transient resource shortage.
- The first action is a re-run: resource availability comes back with the time of day. If it repeats, recommend a quota increase or spreading across zones. Assess the impact before raising it as an incident.
- In the record, separate the surface symptom (startup failure) from the actual cause (quota exhaustion).

The report has `알림 요약`, `가설 (우선순위순)`, `영향도`, `긴급도`, `추가 확인 필요`.

## Several failed together

"Is this one cause cascading" and "is this a transient failure on the provider's side" can be answered only from which errors occurred how many times across all the failed items. Opening a few and answering goes wrong when the unopened ones hold a different error.

- Collect every failed item in the alert and every retry error of each item. Looking only at the earliest and the latest is a sample.
- Count the errors by type and give the distribution. A type is the combination of status code, exception class and failing call site. Different types in the same component have different causes.
- If you could not check them all, give the scope as a number, like 「4건 중 2건 확인」, and limit the conclusion to that scope. Wording that covers the whole, such as 「모두 같은 원인」 or 「일시 장애는 아닐 가능성이 높다」, needs the full count.
- To rule out a transient failure, show by count that transient-type signals (5xx, deadline exceeded, UNAVAILABLE, connection reset, retry exhausted) are 0 across all failure logs. Finding a few permanent errors such as permission or schema is not evidence that there was no transient failure: both causes can be present in one event.
- With two or more error types, do not merge the causes into one; report per type.
- "Same time window, same component" tells you only that they use the same shared resource (bucket, table, service account, region, upstream output). Identify the shared resource and check what actually changed there.
- "It succeeded until the previous cycle" only shows that something changed in this interval. It cannot tell a permanent change from a transient one: a transient failure looks like a step too.
- All retries failing points to a permanent cause. But if the retry span lay inside the duration of an outage, a transient failure explains it as well. Give the time range and count of the retries.

```
실패 건: 전체 <N>건 / 로그 확인 <M>건   (M 이 N 보다 작으면 미확인 사유)
| 오류 유형 (상태 코드, 예외, 실패한 호출 지점) | 건수 | 비고 |
공통 원인 여부: <단일 원인 | 유형 K가지로 나뉨 | 확인 필요: 미확인 건 있음>
일시 장애 가능성: <일시 계열 전수 0건이라 낮음 | N건 있어 배제 불가 | 전수 미확인이라 확인 필요>
공유 자원: <여러 건이 함께 쓰는 자원>
```

## A request to change a threshold

- A derived value that is rebuilt from the source in a fixed way (a hash sum) may be fixed right away.
- A change that loosens a check so that its alert fires less (raising an upper bound or an allowed missing rate, lowering a lower bound or a minimum count) goes through measured evidence and the owner's confirmation. Loosening it without measurement only makes the failure invisible. Present the violations, the current value and the proposed value in a table and get confirmation. If you could not get a measured value, do not change it to an estimate.
- A name that contains `threshold` does not make it a value to fix right away. Upper bounds, lower bounds and minimum counts are all quality thresholds.
- Criteria usually live in a schema definition file (such as `schema.pbtxt`), not in the checker's code, and they are split into families whose names do not overlap: a dataset-wide minimum count (`dataset_constraints`, `min_examples_count`) and a per-value allowed missing rate (`presence`, `min_fraction`, `min_count`). Searching for `presence` alone misses the first, and searching for `threshold` alone misses both. Search all the families at once.
- If the current value is the strictest one (zero missing allowed), the answer is 「문턱이 최대치로 설정됨」, not 「문턱이 없다」.
