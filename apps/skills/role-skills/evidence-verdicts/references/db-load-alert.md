# Database load alert: cause and victim, restarts, recommendations

For CPU, connection, latency and restart alerts on a relational database (MySQL, PostgreSQL, Aurora). The reference time is the alert time.

## Lay out the context first

Query these before analysing: past analyses, parameter changes of the last 30 days, change jobs and DDL that overlap the alert window, platform events, autoscaling state, deploy history. The report keeps one line per field queried; the fields that could not be queried are named together once under `미확인`.

- Empty: write it like 「최근 30일 내 변경 없음」. Query failed: 「조회 실패 (사유)」. A failure is never written as 「없음」.
- A job that overlaps the anomaly window is the first hypothesis. A job outside the window is reference only, written as 「N시간 전 작업」.
- A heavy DDL that overlaps is named a cause only after its table is seen in the top queries, the slow log or lock waits.
- Changes made outside the management tool are not in the history, so 0 entries does not mean 「변경 없음」. If you cannot find who made one, write 「관리 도구 밖 변경, 주체 미확인」.
- `pending-reboot` in the history means "not applied as of the change". If a restart followed, the parameter may have been applied then: on a restart alert, put it among the cause candidates.

## Not just the previous window

Look at the top queries of the previous window together with those at the same time yesterday and the same time 6 days ago. Seven days ago can fall outside the retention of performance data, so use 6.

- Mistake: on a connection alert, a query brought in by a deploy 41 hours earlier was second in load. Compared only with the previous 15 minutes it read as 「호출량 변화 없음」, and a pod scale-out was blamed. The query had been second the day before too, and was not in the top 10 five days before.

How to read the comparison:

- A query that was not in the top 10 six days ago is a new query and the first cause candidate. Absent yesterday as well: it appeared 「최근 24시간 안」. Present yesterday: it appeared 「1~6일 전 사이」.
- A query that was already there six days ago counts as increased only when its calls per second or rows read per call grew 1.5x or more. Six days ago is a different weekday, so ±30% can be ordinary. When the comparison with yesterday and the one with six days ago point the same way, it is more reliable.
- For a new query, find when it was first observed and the deploy just before that. That deploy can lie outside the 1-hour window before the alert and need not be the latest one.
  - Case: the deploy that caused it was 41 hours before the alert, with 8 more deploys after it. The query was first seen 29 seconds after that deploy began.
- Not found: do not guess. Leave 「조회 범위 밖 배포 가능성」. Do not flip to "not new" because the query is missing from a list of new queries.
- If retention blocks six days ago, retry once with five days ago. If that fails too, judge on yesterday alone and say so. The answer names the days actually looked at.
- If the calling service is unknown, do not fill it in with a guess.

## Cause and victim

When CPU or IO saturates, every query slows and all loads jump together. If several top queries worsened at once, check three things before naming rank 1 as the cause.

- Mistake: the top-load query was named the cause. It was a primary-key lookup and a victim; the trigger was two queries normally outside the top 10.

First, work volume. Per query, compare calls per second and rows read per call between the normal window and the anomalous one.

| Observation | Role |
|---|---|
| Work volume unchanged, latency up N times | Victim. It did no extra work; it only queued |
| Calls or rows per call surged | Cause candidate |
| Not in the top ranks in the normal window, newly entered | First cause candidate. Confirmed as new when also absent at the same time yesterday and 6 days ago |

Second, the kind of wait (MySQL).

| Dominant wait | Role |
|---|---|
| CPU | The one burning compute. Possible even on a covering index, with a large scan or an aggregation |
| Table IO, with many rows per call | The one causing physical reads |
| Buffer pool mutex (`buf_pool_LRU_list_mutex`, `hash_table_locks`), with work volume unchanged | Victim |
| Every query on the same mutex | System-level saturation. Blame no single query; the question becomes "what polluted the buffer pool and the CPU" |

Third, where the slow log starts. Count slow entries per minute from 15 minutes before the anomaly to 5 minutes after it, and find the minute the surge began. Query patterns that first appear in its first 1 to 2 minutes are trigger candidates. Do not stop at skimming patterns before and after: find the starting point.

The report gives each query its role and the evidence, for example 「①은 일의 양 그대로, 버퍼 풀 대기 95%. 피해자다. ③은 신규 진입, CPU 지배. 원인 후보다.」

## Cause of a restart

- The text of the platform event is the primary evidence. A FATAL in the error log at the same time is a result of the restart. Put the event on the first line of the cause analysis and the error log under it as 「결과로 남은 로그」.
  - Mistake: from the error log alone the conclusion was "storage crash, platform failure". The event said the read replica was restarted because it had fallen too far behind. The replication lag, the actual cause, had been read as a mere precursor.
- Count restarts by number and time.
- If other members of the cluster restarted at the same time, it is a cluster-wide event. If only the alerting instance did, it is that instance's.
- A parameter auto-tuning message logged in the minute of the restart is a follow-on message.
- The error log is primary evidence only when there is no event at all.

## Read-replica autoscaling and skew

The threshold and the maximum count are the values queried from the current configuration. Write the scaling state as one of three.

- Mistake: the autoscaler's maximum was answered as 4, the count reached so far. The configured maximum was 10.

| Phrase | State |
|---|---|
| 「증설 워밍업 중 알림」 | The average crossed the threshold and scale-out began, but the new replica is not taking traffic yet. Do not call it a scaling delay |
| 「알림 직후 증설 시작」 | The alerting instance rose before the average crossed the threshold |
| 「더 늘릴 수 없는 상태」 | Scaling is stopped, or the maximum count is reached |

Decide skew separately, from the difference between the alerting instance's CPU utilisation and the average of the other replicas. Leave replicas that are warming up out of the average. A state can be both warming up and skewed.

- Mistake: a re-analysis copied 「부하 쏠림」 from an analysis two weeks old without looking at the other replica.

| Difference | Verdict |
|---|---|
| 10 or more | Load concentrated on this instance. Do not write "overall load rose at the evening peak". Put a check of the distribution ahead of any advice to lower the threshold |
| Under 10 | All replicas were high together |
| No other replica | Do not speak of skew |
| No value | Do not assert; write 「다른 복제본 CPU 미확인」 |

## Naming a deploy as the cause

- The search window is from 1 hour before the alert to the alert time. A deploy after the alert cannot be the cause.
- Search by the time the change reached production. Searching by merge time or staging time misses it.
  - Mistake: a change merged 5 days earlier went to production at 14:37 and CPU jumped at 14:39. A search by merge time missed it.
- A rollback deploy has no "included changes". A failed or aborted deploy may still have reached some pods. The same commit going out again is a redeploy with no code change.
- 0 results is not "the app did not change". End each deploy line with 「이상 시작 N분 전」.
- A database behind a proxy shows the proxy pods as the calling host, and its connection count includes the idle pool.

## Before recommending a query fix

To print a suspect query's text in the report, or to give a recommendation aimed at one query (index, hint, rewrite), verify by measurement first. Do not skip this when the cause was set to "traffic surge": the efficiency of the query that made the load is a separate subject.

1. Fix the current plan with EXPLAIN: the index chosen, rows read, filesort, backward scan.
2. Look at the table's existing indexes first. If a usable composite index exists, do not recommend a new one. In PostgreSQL, a partial index whose predicate the query does not satisfy and an INVALID index do not count as existing.
3. Recommendations come in this order: (1) an optimizer index hint, (2) a rewrite that makes the query use an existing index, (3) a new index. Use (1) only when EXPLAIN with the hint shows a measured improvement. "The existing indexes cannot do it" is a conclusion reached after trying both the hint and the rewrite.
   - Mistake: a usable index was in the list, the hinted EXPLAIN showed no gain, and a new index was recommended at once. Changing `ORDER BY id DESC` to `ORDER BY created_at DESC` alone made the query use that index with no hint.
4. Four rewrite patterns to try: replacing the sort column (`ORDER BY id` to `ORDER BY created_at`); turning a function-wrapped column into a range (`DATE(created_at) = ?` to `created_at >= ? AND created_at < ?`); removing a trailing sort column that does not affect the meaning of the result; cleaning up mixed sort directions.
5. When recommending a sort replacement, state the equivalence conditions in the answer: both columns are set at insert and never change afterwards; they increase monotonically in the same direction; the order the service means is newest first or oldest first. It does not hold for `updated_at`, for a time the app sets arbitrarily, or for random IDs. Several rows in the same second can come out in a different order, so with cursor paging leave it as an item for the service owner to confirm.
6. Run EXPLAIN once more on the changed SQL and print index, rows and filesort side by side as numbers. For a rewrite, check that it picks the target index without a hint.
7. For a hint, use an optimizer hint (`/*+ INDEX(table index) */`). `FORCE INDEX` breaks the query with an error when the index is renamed or dropped; an optimizer hint is just ignored then and the query still runs.

- An `ORDER BY … LIMIT n` query that chose a single-column index for the sort may be a common optimizer misjudgement. Compare it by EXPLAIN with a composite index that starts with the equality-predicate columns.
- Three clues to read in the slow log: rows examined far above rows returned (an inefficient scan); a large `Read_prev` (a backward scan); the same `Rows_examined` repeating (retries with the same parameters).
- The mark 「(EXPLAIN 미검증)」 is used only when the verification call actually failed. If verification was not attempted, give no improvement proposal and leave only 「실행계획 검증 필요」. A few calls cost less than an unverified proposal. This covers changes to the query and the indexes; easing the load now (fewer calls of the suspect query, more capacity) can go under `즉시` without it.

## Extra report fields

A full report goes in this order:

1. `조회한 시간 창` (the windows queried)
2. `요약`: target, time, cause, impact
3. `원인 분석`
4. `시간대별 지표 표` (metrics per time slot)
5. `상위 쿼리 비교 표` (top-query comparison)
6. `의심 쿼리 원문과 실행 계획` (suspect query text and plan)
7. A reference to past analyses, or 「신규 패턴」
8. `변경 이력`
9. `관련 배포`
10. `권장 조치`, split into `즉시`, `단기`, `관찰` (now, short term, watch)

- One fact per bullet.
- Under the top-query table put one line comparing the same time yesterday and 6 days ago, with the dates and times queried. List when each new query appeared, and existing queries only when they grew 1.5x or more. If there is neither, write 「쿼리 구성 변화 없음」.
- A rewrite needs a deploy, so it goes under `단기`.
