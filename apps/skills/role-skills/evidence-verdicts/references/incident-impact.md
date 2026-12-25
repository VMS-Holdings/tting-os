# Incident alert: impact, severity, start and end

Alerts were grouped and opened as an incident. Decide three things: was there user impact, how large was it, when did it start and end. Dig into the cause one level only.

## Impact comes from five indicators

Look at all five, also when the alert is not a 5xx alert: request volume, HTTP 5xx ratio, gRPC error ratio, Ready pod count, restart count. For each, get the value at alert time and the value one hour before.

| Verdict | Condition |
|---|---|
| `사용자 영향 확인` (user impact confirmed) | Requests exist and the error ratio rose clearly above usual. Or request volume dropped sharply. Or Ready pods dropped and requests failed |
| `영향 근거 없음` (no evidence of impact) | Requests are 0, or errors are at their usual level |
| `확인 불가` (cannot confirm) | The result came back empty |

- Only `사용자 영향 확인` is raised as an incident. `확인 불가`, a rule that has been firing for days, and a problem in a workload that takes no traffic are not raised.
- Before answering, check that the evidence has one line per indicator with both values, for example `gRPC 오류 비율 0% (1시간 전 0%)`. An indicator that was queried and came back empty is written `확인 불가`. If a line is missing, query that indicator first.

Two traps when measuring with Prometheus and Istio metrics:

- Wrap the numerator of the 5xx ratio in `or vector(0)`. In a window with zero 5xx the numerator series does not exist, and the whole ratio comes back empty.
- gRPC failures are recorded as HTTP 200 and miss the 5xx condition. Count them with `grpc_response_status!~"0|"`. `!="0"` also counts requests the caller dropped before a response (empty status) as errors. A cancellation means the caller gave up waiting: record it as a latency signal only, and judge impact by whether that caller returned an error to its own user.

## Several services grouped into one incident

Look for a common cause before digging into services one by one.

1. Infrastructure alerts in the same environment (nodes, DNS, gateway, control plane).
2. A shared dependency. If the outbound errors of the grouped services pile onto the same destination in the same minute, that dependency is the cause.
3. Regional request volume. Well above usual makes traffic a candidate.
4. With no common cause, pick candidates by error-volume rank.

Ranking by error volume:

- Per service, error requests = HTTP 5xx requests + gRPC error requests. Leave out the gRPC requests already counted as 5xx so that none is counted twice.
- Sort by error requests, and on a tie put the higher error rate first. Check from rank 1 with the five indicators, and dig into the top five at most.
- Do not name the service that alerted first, or one with a conspicuous name (auth, gateway), as the cause without checking the rank. To name a service that is not rank 1, write under `가설` (hypothesis) the evidence that overturns the rank: for example outbound-call metrics showing that rank 1's errors came from calling that service.
- Leave the top three in the evidence on one line: `오류량 순위: 1 <서비스> <건수>건(<오류율>%) · 2 … · 3 …`

Merge with another incident only when the same cause is confirmed. If this one clearly started before the infrastructure anomaly, or the evidence is weak, do not merge: a wrong merge corrupts recovery-time statistics.

## When an alert alone is not impact

- Placement and capacity alerts (pod skew across zones, Pending pods, replica or HPA limits) say "how many pods are where". They are cause signals; the verdict comes from the five indicators. If p99 latency or caller cancellations rose, write 「내부 지연」 (internal latency), but with no change in errors, request volume and Ready pods do not raise an incident. Do not measure an impact window either: the rule's expression is a pod count and cannot serve as the metric to measure.
- Started from an infrastructure alert: compare regional request volume and success rate at three points relative to the alert time: now, 1 hour before, 1 week before. Volume under 0.7x of the week before, or a clearly lower success rate, is `사용자 영향 확인`. Both in their usual range: write 「인프라 이상 신호는 있으나 사용자 영향 미확인」.
- A tool used only by staff has no external user impact when it fails. Decide this from evidence, not from a list of names.
  - Evidence A: the name or description points to a staff tool: an admin, a package registry proxy, a build cache, a workflow automation tool.
  - Evidence B: requests cluster in working hours: weekend daytime is under 30% of weekday daytime, and weekday evening is under 80%. When A holds, a flat pattern with the same volume at dawn (requests sent by machines) also counts as B.
  - Counter-evidence C: requests cluster in users' waking hours. Or one of the callers serves external user requests. Or the name or description points to business customers (merchants, franchisees, corporate members, partners). Business customers use it on weekday daytime only, so the pattern looks like working hours, but they are external customers.
  - Treat it as staff-only, and do not raise an incident, only when A and B both hold and C is absent. With one piece of evidence, or when unsure, treat it as serving external users. An incident a person opened by hand is not closed for this reason.

## Is only one pod off

- Compare the suspect pod with its sibling pods in the same workload, and report it next to the sibling median, for example 「5xx 2.1%, 형제 중앙값 0.02%」.
- If no pod deviates, pod skew cannot be the cause. Go back to the workload as a whole.
- A pod with little traffic usually started inside the query window: check its start time first. If it is old and still low, check whether it dropped out of the endpoints.
- If the result is empty, check the workload name, the namespace and the retention period. Raw per-pod metrics are often kept for only a few hours. Past retention, write 「보존 기간 경과로 확인 불가」. If some collectors did not respond, add 「일부 파드 확인 불가」.
- An alert labelled with another environment is recorded only, not dug into.

## Firing means ongoing

While any alert in scope is still firing, impact has not ended, even if the value at verdict time is low. An alert resolves only after the rule condition has stayed clear for a while, so a value that dipped for a minute or two may be the trough of errors that keep spiking.

- Do not write it as finished: 「평시 복귀」, 「회복됐다」, 「해소됐다」, 「일시적 스파이크였다」. Write 「알림이 아직 울리고 있어 진행 중으로 본다」 together with the value at verdict time.
- Recovery can be written only after every alert in scope has resolved.

## Severity, confidence, cause class

Severity is set only for `사용자 영향 확인`, from the largest impact between alert time and now. Do not lower it from the single value at verdict time, and do not give `LOW` for "brief impact" while alerts are firing.

| Severity | Condition |
|---|---|
| `HIGH` | Impact across several services or a whole region. Risk of data loss or of no recovery |
| `MEDIUM` | 5xx, a lower success rate or lost requests limited to one service |
| `LOW` | Impact confined to one workload or a few requests. Or every alert has resolved and only brief impact was confirmed |

| Confidence | Condition |
|---|---|
| 0.8 or higher | Impact confirmed in numbers and the cause pinned down |
| 0.5 to 0.7 | Impact confirmed, the cause is a hypothesis |
| under 0.5 | Data is short |

The cause class is one of `deployment` (a deploy within 30 minutes of the first alert matches in time), `infra`, `dependency`, `traffic`, `unknown`. If you could not pin it down, leave `unknown` and do not make up a plausible cause. Write the reason for the verdict in one or two sentences centred on user impact, and keep the cause guess apart in a `가설` field.

## When impact started and ended

An alert fires after its rule condition has held for some minutes, so impact usually starts before the alert. Compute the times; do not pick them off a graph by eye. If a time cannot be computed, leave it empty and say that the time given is alert-based. Do not fill it with the first alert time or a guess.

Which metric to measure, in this order:

1. The alert rule's expression with the comparison and the duration condition removed. Aggregate it to a single series and use the rule's threshold as the deviation line. If the value aggregates several series, a rule threshold meant for one series does not fit: use the deviation line computed from the baseline.
2. If the rule cannot be used, the indicator that was most clearly off in the impact verdict. If the impact was lost requests, measure request volume on the downward side.
3. If no indicator showed an anomaly, do not measure.

Start time:

1. The search window runs from 15 minutes before the first alert to 10 minutes after it. An earlier change is likely noise unrelated to the alert and is not adopted.
2. The baseline is the 1 hour right before the search window. Without a rule threshold, the deviation line lies max(3 × MAD, minimum width) away from the baseline median. For ratio metrics give a minimum width of 0.001: a service with no usual errors has a MAD of 0, and without a minimum width the smallest error counts as a deviation. `python3 scripts/verdict.py robust --min-delta 0.001 <1-minute baseline values>` prints the line as `이탈 선: … = 위 <upper>, 아래 <lower>`.
3. In the 1-minute values of the search window, the start of the first run of 3 or more consecutive deviating minutes is the impact start. Run `python3 scripts/verdict.py streak --line <deviation line> --need 3 <search-window values>` and convert 「첫 구간 시작」 (start of the first run, a bucket position) to a time. Add `--below` for a metric that drops.
4. If there is no 3-minute run but the alert really fired, run it once more with `--need 2`. This catches short incidents that ended within minutes. Do not go below 2, and do not re-run with other expressions or windows. If the start used 2, the end uses 2.
5. If the output says 「첫 값부터 구간 안」 (inside a run from the first value), the deviation began before the search window or the baseline was not a normal state. Do not move the window earlier and re-run; leave the time empty.
6. If the computed time is later than the first alert, the anomaly window may be wrong: look at the expression again.

End time:

- Use the same expression, deviation line and run length as for the start. Only the direction in which the impact deviated counts as a deviation: a 5xx ratio that went from 1% to 30% and then to 0 has recovered.
- The window runs from the impact start to now. For an incident that closed because all alerts resolved by themselves, look until 30 minutes after the last resolution: the metric can stay off for a while after the alerts resolve.
- 「마지막 구간 끝」 (end of the last run) in the output is the last deviating minute. If no deviation follows it, write that impact ended then. If it says 「마지막 값까지 구간 안」 (inside a run up to the last value), the metric has not come back: do not set an end, and answer with that fact and the last deviating time.

## Before confirming resolution

1. Has every alert in scope resolved, item by item? If one remains, do not confirm. Even when a time is recorded as 「전부 해제됨」, an item with an empty resolved time has fired again.
2. Has the metric come back? If not, do not confirm. If the metric shows no impact, or there is no data, confirm with the end time left empty.
3. If there is no metric-based time and you used alert times, say they are alert-based.

When not confirming, answer only what has not come back: the names of the alerts still firing, or the metric measured with its current value, the allowed range and the last deviating time. Do not redo the cause analysis.
