# Watching a deploy or a config change

Follow a change stage by stage until it reaches production, then report in numbers whether the metrics of the services it touches differ from before. Query and recommend only. Approval, canary promotion and abort, rollback and flag changes are recommended with the reason when the numbers call for one, and carried out by the change's owner.

## Confirm the rollout path first

The path decides what to wait for, when it is finished and what to compare along. Do not assume a path: confirm how that repository actually deploys.

- Mistake: a staging stage was assumed for a repository that has none.

| Path | Reaches production | Compare along | Where it goes wrong |
|---|---|---|---|
| Code deploy with a canary | When the canary finishes | Canary revision against stable revision | |
| Config-only deploy | Seconds after merge. No pod restart and no new deploy record | Changed screen against untouched screen. Every pod reads the new value at once, so a canary comparison is impossible | Waiting for a new deploy record and reporting "not rolled out yet" is a wrong report. No anomaly for 15 minutes after rollout counts as stable |
| Pipeline where merge is production | The next scheduled run after merge | The result data that run leaves | "Deploy done" and "the code ran" are different moments. Compute the first run after merge from the schedule expression. A fixed interval such as "1 hour after merge" has no run to look at in a daily pipeline |
| Repository that needs a tag or an approval after merge | When the remaining steps finish | The rollout check defined for that path | Reporting "applies from the next run" on seeing the merge alone is wrong. List the remaining steps as things a person must do |
| Feature-flag release | Right after a person saves it | The window just before the release | Take the release time as the first window in which calls on the new code path jump. The time someone said 「공개할게요」 can differ from the time it was saved. If calls already exist in a pre-release stage (staff only), record that level in the baseline |

- A piece of work that takes two paths is watched as two. When a flag is released after a deploy, deploy completion and release are different moments, so each gets its own baseline.
- A production approval ships every undeployed commit piled up until then. A tag deploy also ships the commits since the last tag. Put that commit list among the cause candidates.
- A green deploy workflow does not tell "succeeded" from "did nothing". If the pre-merge tests validate only config rules, failures such as 0 rows or a missing permission show only at the first run. What an orchestrator calls success goes as far as job submission. Confirm rollout from the data the change leaves.
- A step that can take tens of minutes (a schema sync, for example) is not judged failed after a few minutes even when its output seems stuck.
- Read repository content from the default branch (`git show origin/main:<path>`). The local working tree may be on another branch and is not evidence.

## What to watch

- Not only the metrics of the changed service: also the services that the changed code calls or loads into.
- First compute the share of the new call volume in the callee's total requests. If the share is small, most of the change in load metrics is time of day, and errors and p99 are the signals that matter.
- For a change to a query condition (filter, sort, period), compare the result counts of the old condition and the new one. Error rate and latency do not show candidates quietly shrinking.
- If something with the same name but a different input (a model, for example) was swapped in, find every caller of that name in the configuration, experiment-arm settings included. A caller that does not send the new input fails the request outright.
- Look at the alerts people defined (dashboard alerts, error-tracker alerts) before criteria you chose yourself. If the plan document has a limit, use it. If you use a criterion of your own because there is none, say so in the report.
- Do not copy a dashboard panel's query as is. For a query used for the first time, look at the label values first with `count by (<label>) (<metric>)`: a wrong label returns an empty result with no error.
  - Mistake: one panel filtered on a label value that does not exist and had always looked empty.
- A metric that counts only requests carrying a label shows half of the total or less. Do not use it as total request volume.
- A screen that answers with a fallback when a dependency call fails shows no rise in 5xx. Its 5xx ratio alone hides an outage of the dependency. Look at the counts per response code in the client metrics of the calling side.

## Baseline

- The window just before rollout: 1 to 2 hours ending at least 5 minutes before the rollout time. Rate windows are 2 to 5 minutes, so the last minutes before rollout already contain post-change data.
- The same time yesterday is a secondary view only. One screen's p99 differed between 0.55 s and 0.8 s a day apart, and in the morning request volume and cache CPU rise by themselves. Comparing with yesterday reads ordinary variation as a regression.
- Put the baseline values in the first report as they are.

## Repeated checks

- Each check's instruction carries the baseline values and the values of the previous round. Without context carried between rounds there is no basis for judging 「늘었다」.
- The instruction of a scheduled check must be executable by a new session that knows nothing of this conversation. Fill every field below. With a blank, the new session judges without a baseline or looks at the wrong deploy.

```
[대상] 저장소, PR, 병합 커밋, 태그, 배포 ID
[경로] 반영 경로
[지금까지] <시각> 기준 어느 단계인지
[이번 확인] 단계 확인 명령, 지표 조회식, 볼 알림과 직전 확인 시각
[기준선] <구간>: <지표=값, 지표=값>
[판정 기준] 한계선. 스스로 정한 기준이면 그렇게 적는다. 확인 불가는 통과로 치지 않는다
[사람이 할 일] 승인, 승격, 롤백, 플래그 변경과 남은 확인 항목
[다음] 진행 중이면 언제 다시 볼지. 끝났으면 무엇을 예약할지. <시각>까지 진전이 없으면 예약을 멈추고 그 사실을 남긴다
[답글] 말투와 모양
```

| Situation | Next check |
|---|---|
| Waiting for a person's approval | In 1 hour. After working hours, the next weekday morning. Include a check that detects that deploy going out, whoever approved it |
| Right after rollout | Every 20 minutes until 60 minutes after rollout |
| New issues in the error tracker | 60 minutes after rollout. Only issues first seen after rollout |
| Pipeline | After the next scheduled run finishes |
| Post-analysis | The day after the observation period ends |

Cancel a scheduled check that is no longer needed.

## Verdict

| Verdict | Condition | Report |
|---|---|---|
| `정상` | Within the limit against the baseline | Numbers only |
| `이상` | Over the limit. Or a related alert newly fired after rollout | Numbers, baseline, alert link, the action you recommend (a rollback, turning the flag off) and how to take it |
| `확인 불가` | No sample: staging has no traffic, the value is `nan`, or loading is late | Not a pass. Say what was missing and the check that settles it (opening that screen in the staging app, for example) |

- Mistake: after a staging deploy that screen had only 4 requests, so whether the new call went out could not be judged. It was confirmed only after a person opened the screen.
- Do not mix "the metric did not change", "it was not rolled out" and "could not confirm".
- When new calls are 0, decide by environment. In production, with targets that have the flag on, 0 is `이상`: it was not rolled out, or the condition branch is wrong. In staging, with hardly any requests to that endpoint at all, it is `확인 불가`.
- Read errors as a ratio to requests, not as a count, and along the comparison axis. When the ratio rounds to 0% or the sample is small, give the count too.
- A p99 from a coarse histogram (steps of 0.5 s, 1 s) is stated as approximate.

### Was it rolled out

Confirm from the data the change leaves. Before reading an empty result, check these:

- A log table that loads late: see how far it has loaded with `MAX(<time column>)` first.
- A range past partition retention returns 0 rows with no error.
- A newly created subscription catches only messages published after it was created. A new job's workers return 0 for the minutes they take to start.
- With an Elasticsearch mapping of `"dynamic": false`, filtering on a new field returns 0 until a full reindex.
- After redeploying a stream job, check that only one job remains. If the old job runs alongside, the values mix.

If every value is 0 or empty, rule out in this order:

1. You looked at the wrong column. This is the most common. Query an existing value in the same row that this change did not touch; if that is empty too, the column is wrong.
2. A population of mixed kinds was not filtered by kind.
3. Only after both, write that the source is empty.

- Mistake: with the wrong column, the conclusion was "it rolled out but the values are not arriving".

### Reading signals

| Observation | Reading |
|---|---|
| The changed screen and the comparison target rise together. Canary and stable rise together | Not a problem of this change. Overall load or a dependency |
| Only one layer's p99 rises | The other component that layer calls |
| `Canceled`, `DeadlineExceeded` while the canary is being widened | Cache warm-up on the new pods. A problem only if it does not come down after the widening ends |
| Server-side failures such as `Internal`, `Unavailable` | Report at once |
| Failures spread evenly over the pods | The dependency. Concentrated on one or two pods: those pods |
| Desired replicas pinned at the maximum | A value clipped at the maximum. How many more were needed cannot be known from it |

Before recommending a canary abort, check three things:

1. Count the error logs per node and per pod. If they concentrate on one or two nodes and the per-pod count on the other canary pods equals stable, report a node problem.
2. Whether the component that raised the errors is one this change touched.
3. For 2 to 3 minutes right after new pods start, external lookup failures can pile onto certain nodes and then subside. Do not judge from that span alone.

### Reading alerts

- An alert that newly fired after rollout is an `이상` candidate. One that kept recurring before rollout is probably unrelated. Decide "new" by whether the same title appeared in the pre-rollout window, and note that time.
- Before turning an automatic notice into a to-do, read the condition under which it is sent.
  - Case: a notice saying 「○○ 를 배포해 주세요」 was posted unconditionally whenever a certain file changed.
  - Case: a deletion notice carried only the deletions that failed. Success sends nothing, so whether something was deleted had to be queried directly.

## Report

A report to the watch thread is only these short bullets with numbers, not the four labeled fields of `SKILL.md`. No commentary and no guesses; add one sentence only on a line that has an anomaly. The first line is the current stage.

```
- <시각과 시간대>, <단계> 뒤 +20분
- <새 호출> 10분당 <건수>건, 전부 OK, p99 <값> (기준 <값>)
- <화면> p99 <값> (기준 <범위>), 5xx 10분당 <건수>건 (기준 <범위>)
- <불리는 서비스> 오류 <값>, p99 <값> (기준 <값>)
- 알림: 새 알림 없음 (반영 전부터 되풀이되던 <제목> 제외)
- 확인 불가: <못 본 것과 까닭>
```

- Write 「비교 대상」, not 「대조군」: the latter is confused with the control group of an experiment.
- Put the time zone on every time. Tools usually print UTC.
- The team reads the report in the thread as posted. Write what is still open as a fact about the change (「카나리 리비전 오류율 미조회」), not as what you did not receive.
- Number what is left to check or decide (a check on a real device, an approval, a flag change), naming the role that does each.
