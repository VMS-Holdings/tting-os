# Periodic checkup: verdicts against a baseline

A checkup run every period to find signals that worsen slowly without reaching an alert threshold. So each value is judged as a change against its baseline: the same time 24 hours ago and 7 days ago. The criteria below were set while checking the control plane and gateways of an Istio service mesh with Prometheus and Loki. For another target, drop the criteria table and reuse the method.

## The verdict is the result of an expression

- Turn a criterion that combines a ratio with a size floor into a verdict expression and put it in the query. A result means `이상`, an empty result means `정상`. Do not raise an item the expression calls `정상` to `이상` because the value looks high.
- With only values in hand, use `python3 scripts/verdict.py compare`; add `--down` for a criterion on a decrease.
- Only simple criteria such as `> 0` or "available < configured" are judged from the value directly.
- For every metric get the three values now, 24 hours ago and 7 days ago side by side, and write them as they are.
- An empty result or an error is `확인 불가`. If other metrics from the same source are empty or dropped as well, list the item under `수집 이상 의심` instead (next section). When the expression that yields the value is `확인 불가`, the empty result of the verdict expression is not read as `정상` either. The exception is a counter that has no series until its first event; such items are marked 「결과 없음은 0」 in the criteria table.
- In PromQL, `offset` goes right after each selector: `sum(x{…} offset 7d)` is right, `sum(…) offset 7d` is a parser error. In a division, put it on the selectors of both the numerator and the denominator.

## A collection fault is not a fault of the target

In either case below, do not judge the item. List it apart under `수집 이상 의심` (suspected collection fault) with severity `warning`. People need to know when the checkup keeps returning `확인 불가` or when a metric itself is wrong.

- The current value is empty, or fell below half of the value 24 hours ago, and other metrics from the same source are empty or fell with it.
  - Case: only some shards of a sharded Prometheus answered, and the proxy count and the sidecar count both dropped to a third at once.
- A quantile (p99) is exactly equal to the top histogram bucket. This happens when the bucket label `le` is written in two ways (`"1"` and `"1.0"`) and `sum by (le)` splits the buckets.
  - Case: for an hour right after a change to the scrape configuration, push-time p99 read 30 s, the top bucket.
  - Check: list `le` over the whole hour with `count by (le) (count_over_time(<bucket metric>[1h]))` and cite the boundary that appears in two spellings. An instant query misses the mix, because the series with the old spelling has already ended.

If the number of connected proxies fell and the count that the sidecars report themselves fell with it, treat it as a collection fault: had the connections dropped, the sidecars would still be up.

## Where comparisons go wrong

- Do not compare a quantile by ratio between bucket boundaries. In a sparse histogram (`0.01, 0.1, 1, 3…`) a p99 that lies between boundaries is interpolated, and it swings tenfold between 0.09 s and 0.95 s depending on whether slow samples pass 1%. Judge such a metric only against a fixed criterion (1 s or more) and record changes below it as context.
  - Mistake: because of the single 0.1 to 1 s bucket, push p99 flipped between anomaly and resolved for three days as "10x of 7 days ago". The mean was 0.03 to 0.06 s.
- Do not compare instantaneous values of a sawtooth metric. Memory under GC, or a count that spikes for a few minutes during a deploy, gives a verdict that depends on which side happened to catch a peak. Compare 1-hour averages (`avg_over_time`), or the minimum of the current hour against the maximum of the baseline hour.
  - Mistake: a moment when memory that is normally 200 MB spiked to 350 MB was judged "1.75x of 7 days ago". The count of services without endpoints moved 4, 236, 0 within one hour.
- A metric that bursts and then returns to near 0 is compared by 24-hour averages. A 1-hour window against the same time 7 days ago makes the ratio jump at every hour where the baseline is near 0. A slow worsening trend stays visible in the 24-hour average.
  - Mistake: over a week of 1-hour comparisons the same item tripped 15 to 16 times. The ratio of the 24-hour averages stayed at 1.0 to 1.5x.
- A ratio carries a size floor. One criterion can serve a cluster with dozens of proxies and one with tens of thousands only as a ratio to its own baseline, and without a floor that ratio grows without bound in a small cluster whose baseline is near 0.

## Criteria

Item names are written exactly as in the first column.

| Item | `이상` when | Note |
|---|---|---|
| `설정 수렴 p99`, `xDS push p99` | 1 s or more | No ratio comparison. Under 1 s is context |
| `설정 변경 push` | The 24-hour average of CDS, LDS and RDS pushes is 10 per second or more, and 3x or more of the 24-hour average 7 days ago | A sign of frequent deploys or a controller loop |
| `expired nonce` | The 24-hour average is 1 or more per proxy per hour, and 3x or more of the 24-hour average 7 days ago | Proxies cannot keep up with pushes |
| `연결 프록시 수` | 0.8x or less of 24 hours ago, and down by 50 or more | Against 7 days ago only list the values, so that a planned resize does not trip for a whole week. An ordinary shrink from 38 to 26 is not raised |
| `istiod 메모리` | The 1-hour average is 1.3x or more of the same window 7 days ago, and up by 256 MiB or more | Only growth against 7 days ago counts. A high ratio to the memory request is a sizing matter and goes to context |
| `xDS 거부` | Above 0 | 「결과 없음은 0」 |
| `설정 충돌` | Only when higher than 7 days ago | An old conflict whose count has not changed is context only |
| `엔드포인트 없는 서비스` | The minimum of the current hour is 5 or more above the maximum of the same window 7 days ago | Trips only when it stayed up for the whole hour |
| `istio-system 재시작` | Above 0 | |
| `루트 인증서` | Days left under 30 is `warning`, under 7 is `critical` | |
| `버전 분포` | Two or more version tags, and the same minority tag was there 7 days ago | Old sidecars left behind by an upgrade. A tag that was absent 7 days ago is only noted as an upgrade in progress |
| `게이트웨이 가용 레플리카` | Available is below configured | |
| `게이트웨이 메모리` | 0.8 or more of the limit, or 1.3x or more of 7 days ago | For an "or" criterion judge the two parts separately; one `이상` makes the item `이상` |
| `게이트웨이 연결 수` | Not judged | A traffic change can be the cause of other metrics, so it goes to context |
| `게이트웨이 overflow` | Connection-pool overflow above 0 | Some upstream is hitting the circuit breaker |
| `istiod 로그` | error and warn lines are 20 or more in 15 minutes | Counting is described below |

- Case: the ratio of memory to request (4.7x) was the same all week; putting it into the verdict produced a warning every hour.
- Case: three conflicts with an unchanged count came from a Service that declared the same port twice, as TCP and as UDP (port 9094 of Alertmanager). Istio does not tell UDP apart and drops the second declaration. There was no traffic impact.

A verdict expression joins the ratio condition and the floor with `and`. Two examples:

```
# Connected proxies: 0.8x or less of 24 hours ago, and down by 50 or more
sum(pilot_xds{cluster="<cluster>"}) / sum(pilot_xds{cluster="<cluster>"} offset 1d) <= 0.8
  and sum(pilot_xds{cluster="<cluster>"} offset 1d) - sum(pilot_xds{cluster="<cluster>"}) >= 50

# Services without endpoints: minimum of the current hour is 5 or more above the maximum of the hour 7 days ago
min_over_time(max(pilot_eds_no_instances{cluster="<cluster>"})[1h:5m])
  - max_over_time(max(pilot_eds_no_instances{cluster="<cluster>"} offset 7d)[1h:5m]) >= 5
```

## Log trend

Count log lines by anchoring the level column with tabs. Istio log lines have the shape `<time>\t<level>\t<scope>\t<message>`.

```
sum(count_over_time({<control-plane selector>} |~ "\t(error|warn)\t" [15m])) or vector(0)
```

- Do not use `|= "error"`: it also matches info lines that mention a workload with `error` in its name.
  - Mistake: 150 lines matched in an hour, and all of them were such info lines.
- With `or vector(0)` attached, no matching line gives the value 0. In this expression 0 is `정상`.
- On `이상`, read a few raw lines with the same filter and note the scope and message that repeat.

## Against the previous checkup

- Given the previous checkup's result, also decide whether each anomaly is `신규` (new), `지속` (continuing) or `해소` (resolved).
- With no previous checkup do not write 「신규」: there is no history to compare with, so it is `(첫 검진)`. An anomaly that was also present in the 7-day baseline is `(첫 검진 · 7일 전에도 있음)`.
  - Mistake: a first checkup said 「신규, 7일 전부터 있었음」.
- Write the name of an anomalous item exactly as in the first column of the criteria table, and `수집 이상 의심` exactly. Where only new anomalies are announced by comparing names with the previous checkup, a renamed item reads as a new anomaly and is raised again every period.

## Before answering

- For each item written as `이상`, check that its evidence is a non-empty verdict-expression result or the value of a simple criterion. If the evidence is "the value looks high", take it out of `이상` and move it to context.
- Query each `이상` item directly at least once to narrow the cause candidates. Skip this step when there is no `이상`.
  - Mistake: "find which pod it concentrates on" was left as a recommendation. One split by pod showed 452 against 196.
  - An aggregated metric: split the same expression with `sum by (pod)` to see which pod it concentrates on.
  - Latency, expired nonce, a drop in proxies: find the start time in the trend of the last 6 hours.
  - Config conflicts and xDS rejects: split to see which pod reports them, and find the resource name in the logs. Check first for a Service that declares the same port twice with different protocols.
- Query `istioctl` with a namespace or a pod given. Querying the whole mesh makes control-plane memory surge.

## Severity and layout

| Severity | Condition |
|---|---|
| `info` | No `이상` and no `수집 이상 의심`. Notable changes stay as context only |
| `warning` | One or more `이상`, or a `수집 이상 의심`. Service impact is not confirmed |
| `critical` | There is evidence that an anomalous item leads to impact on user traffic now: gateway available replicas stay short, a sharp drop in proxies is confirmed not to be a collection fault, or the certificate has under 7 days left |

- An `이상` item carries its values now, 24 hours ago and 7 days ago, and the verdict-expression result it rests on.
- `정상` items show the current value only, grouped one line per group.
- `확인 불가` items say what was empty.
