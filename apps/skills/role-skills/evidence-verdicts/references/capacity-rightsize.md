# Resizing resources: CI runners and containers

For deciding from measured usage whether to move a resource tier up or down. The rules come from measuring self-hosted GitHub Actions runners (ARC) on Kubernetes with Prometheus metrics. Runners are assumed to have request equal to limit. Under that premise moving up costs money and moving down risks throttling and OOMKill, so either direction needs numbers.

## Measuring

- Fix the reference time T once, in UTC, and use the same T in query windows, the report and the change description. If a run started right after T, move T to after that run ended and state the new T in the report.
- Look at 24 hours or more. With less, give no recommended value: widen the range and measure again. A single 6-hour window misses a job that runs once a day, a deploy pipeline and a nightly batch entirely. Moving down because they were not seen brings throttling or OOM at the next run.
  - Mistake: proposing a downsize from the value of one opened window was the most common accident.
- Query in 6-hour windows and use, per job, the maximum over the windows. A maximum taken in pieces is the same, so no accuracy is lost. To widen the range keep the windows at 6 hours and add more of them: 7 days is 28.
- A job present in some windows and absent in others simply did not run at those hours. Do not read the absent windows as 0; use the maximum over the windows where it is present.
- On a timeout, shrink the window to 3 hours. Do not lengthen the subquery step (5 minutes): with a 1-hour step the peak of a 10-minute job is missed entirely.
- Fix the rate window at `[5m]`. A window of 1 to 2 minutes produces phantom peaks above the limit from scrape-interval jitter, and that value turns straight into an over-recommendation.
  - Case: 22 to 25 cores were recorded on a 16-core runner.
- Know what each value is.
  - CPU is the peak of a 5-minute average. Bursts of a few seconds are smoothed away.
  - Memory uses `max_over_time(…[5m])` to catch the peak at scrape resolution. One point every 5 minutes misses the spikes in between and puts the peak too low, and a downsize on that value causes OOM.
  - Per-container peaks are added up, so the result is slightly above the true simultaneous peak. The error is on the safe side.
  - If a short job or a momentary burst is suspected, hold the downsize.
- A rarely run repository leaves a whole continuous 24-hour window empty. Do not end with `미측정` on the empty window: take the run times from the run history and add windows that cover them. If there are nightly or weekly runs, add the windows at those hours too.
- Do not query through the data source of another environment. With no data there, the wrong verdict is `미측정`.
- When joining job-info metrics by pod name, do not collapse the time axis. Runner pod names are reused, so collapsing attaches several jobs to one pod and the join fails. Only a point-in-time join is right.
- When a person reads dashboard values out because you cannot query, do not judge until all four windows (24 hours together) are in. With only some of them, ask again for the rest; if they never come, it is `데이터 부족`.

## Formula

required cores = max(CPU peak ÷ 1.2, Mem peak ÷ (memory per core × 0.9))

Choose the smallest tier that allows a CPU peak up to 120% of the tier's cores and a memory peak up to 90% of the tier's memory. Both conditions must hold, and the bounds are inclusive. For example, staying on a tier of 4 cores and memory 16 requires a CPU peak of 4.8 or less and a memory peak of 14.4 or less.

Do not convert by hand. Give the tier list and the script decides.

```
python3 scripts/verdict.py tier --tiers 1:4,4:16,8:32,16:64 --current 16 \
    --cpu-peak 6.2 --mem-peak 20.5 --hours 24 --points 40
```

`--tiers` takes `cores:memory` pairs, and `--mem-peak` is given in the same unit. `--points` is the number of valid samples. A missing value is `-`. Without `--hours`, or with less than 24, it prints `확인 불가`; without a memory peak it prints `제외`. Copy the `판정:` line as printed.

A required-core figure computed from averages is reference only. If it differs from the peak-based one by two tiers or more, say so in the change description.

## Grounds for moving up and for moving down

- CPU utilisation is not a ground for moving up. With request equal to limit, CPU at 100% means it was clipped there. How much more it wanted shows only in the throttle ratio, and throttling slows a job without failing it. Do not propose moving up on high throttling: leave it as `이미 적정` and put the throttle figure in the reason.
- The only ground for moving up is memory: a memory peak above 90% of the tier's memory. OOMKill fails the job. If memory could not be checked, hold the upsize and report that.
- For moving down use the formula alone. Do not stack more conservative rules on top of it. A job is left where it is only for a reason in the table below.
- If it does not fit the largest tier, propose splitting the job and change no file.

## Jobs left unchanged

| Reason | Condition |
|---|---|
| `데이터 부족` | Effectively one valid sample. Or the windows that were to be read out never all arrived |
| `미측정` | A job that is in neither the query results nor any window received |
| `매핑 불명` | One job was observed on several runner sets. Or the job in the metric and the job in the file do not clearly correspond |
| `이미 적정` | The fitting tier is the current tier |
| `잡 분할 필요` | It exceeds the largest tier |
| A slot with a fixed purpose; write that purpose as the reason | A move that changes the architecture (x64 and arm). A move down into a pool set apart for another purpose. A special job placed there on purpose |

- A job absent from the results is `미측정`, not zero usage. A job of tens of seconds is missed by the evaluation points and comes back empty. Do not move it to the lowest tier.
- Confirm a single sample by counting the evaluation points (`count_over_time`). For values read out by a person, by whether the job appeared in only one of the four windows. A peak equal to the average is not by itself `데이터 부족`: a healthy job with steady usage looks the same.
- Jobs under 1 minute have a supplementary measurement. Measure each run's span widened by 30 seconds on each side, at a 15-second step; if memory was captured in 2 or more runs, a downsize may be proposed with `CPU 미측정` shown in the table. A person decides. Keep the span narrow, about 2 minutes per run, and use only the runs that were captured. CPU and throttle need two samples for a rate and are usually empty for such jobs.

## Matching the job in the metric to the job in the file

- Do not read the observed runner set as the current setting. The current setting is `runs-on` in the workflow YAML. If the two differ, follow the YAML.
- The job name in the metric is GitHub's display name. It can be the job key in the YAML, the value of `name:`, or a name expanded by a matrix.
- The form `a / b` is a call to a reusable workflow. The place to change is `runs-on` in the called workflow file. If that file is in another repository, only report. If the called workflow takes the runner as an input, change the runner input under `with:` on the calling side.
- When several runs share one `runs-on` (a matrix, a reusable workflow), group them by the place to change and apply the largest tier those runs need. If any one of them is `미측정` or `매핑 불명`, do not touch the shared value.
- When jobs with the same display name exist in several workflow files, the metric mixes their runs. Check in the run history whether each file ran; list the files with no run in the measured period separately and ask a person whether to apply the change to them.
- Read the YAML from the default branch (`git show origin/<default branch>:<path>`). Take the default branch from the repository metadata, not from the order of the branch list.
- If the correspondence is not certain, do not guess: report `매핑 불명`.

## Tables for approval

```
변경 제안:
| job_name | 파일:줄 | 현재 → 권장 | 근거 | CPU peak | Mem peak | 측정 창 |
|---|---|---|---|---|---|---|

변경하지 않는 잡:
| job_name | 사유 |
|---|---|
```

- Also state how many moves up and how many moves down there are, the UTC ranges of the windows, and whether the values were queried directly or read out by a person.
- Change only approved values. The only things that may change are the `runs-on` value and the runner input named above. Leave formatting, comments and neighbouring code alone.
- Measure again 1 week after applying.
