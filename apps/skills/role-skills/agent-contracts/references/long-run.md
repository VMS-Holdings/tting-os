# A run of hours with nobody watching

Four things hold for the hours when no person is there.

1. Everything a person has to decide is collected once at the start, with numbers, and frozen in a file. A question asked midway leaves the run standing until someone answers.
2. After that the run does not ask. It stops only at a stop condition fixed at the start, or at an action that was not approved then. Without stop conditions a run keeps going while cost or quality collapses.
3. After an interruption, read the progress file and resume from the first step that is not finished. Resuming from memory repeats work already done.
4. Whether the run is finished is known by counting what was actually recorded. The job status is not evidence.

`scripts/longrun.py` does the arithmetic: the quote table, the progress lines and the verdict on whether to stop. You supply the counted values.

## 1. Preflight

Before asking anything, check what can be checked by reading alone. A check that leaves a record becomes the first step after approval. Repeat the preflight whenever the session changes.

- Finish login and permissions here. If they expire midway, the run stops with nobody there.
- Confirm that a tool works by calling it. Confirm write permission after approval, by running about ten items with the account the run will use. A permission lookup can pass while the run account is blocked.
- Separate the tools the run cannot start without from the tools it can do without. Without one of the first kind, do not start. Without one of the second kind, proceed and write 「미확인」 ("not verified") on each result that tool would have verified.
- Check that the consumer of the results has a place to receive this run's results. If it has none, the run reaches nothing: put that fact in the first question.
- Do not take a secret through the conversation. The user enters it in another terminal window, with a command that prompts for the value; the agent only confirms with a status command that does not show the value. Do not use a value pasted into the conversation: tell the user it is now in the conversation log and should be reissued.

## 2. Quote, then ask once

Nobody can be asked for hours, so find the forks the run will meet and ask them all before it starts.

- Look up the values a query can give, show them together and take corrections only.
- Count the items for each scope option and run `quote` for cost and time. Use a unit cost that has a measured source and state the source. A unit cost with no source once left the recorded cost at little more than half the real one.
- Confirm the condition that selects the targets in the settings and the code. Do not infer it backwards from the distribution of the results.

Ask the following in one message, with numbers. Each line carries a proposed default, so the person changes only what they want changed.

| Decide | Proposed default |
|---|---|
| Scope | The person chooses. Show count, cost and time for each option side by side |
| Budget cap | 1.5 times the quoted amount |
| Quality bar | In the small trial, the share of items not recorded (the failure rate) is at most 2%. Add bars the job needs (for example: unreadable responses at most 2%; the share of empty values not more than 20 percentage points above the same share in the regular processing) |
| Run window | Start and end of the hours when the run may go. If several windows are needed, list them all |
| When the window ends | Stop and resume in the next window. Also state what running past the window would cost |
| Items not done | Retry up to twice. If they are still not done, the existing value stays. Deleting the empty records this run left, in order to retry, is approved here as well |
| After verification passes | Go on to the main run or the apply without a person. If a person is to look first, write that point as a person's step |
| What only a person can do | Say when and what to press, so the person keeps that time free when approving. Fit it into the hours the person said they have: a step that would fall after they leave is moved before it (section 3) or the work behind it waits for the next window, and the message says which |
| Check interval | 10 minutes |

Once approved, write the conditions and the steps into the progress file (`references/progress-file.md` has the format). From then on every step reads its conditions from this file, not from the conversation.

- The run label (`run_id`) is a name used for this run only. Put the ticket number or the date in it so rounds do not collide, and do not reuse a name that already exists where the results accumulate. Counting and rollback are tied to this name; with a collision you count or delete someone else's records.
- For each step write who does it (`에이전트` or `사람`) and the condition for calling it finished. The condition has to be something you can check by running it.

## 3. Small trial

Run a small amount first, in the same shape as the main run, to measure unit cost, throughput and quality.

- About a thousand items show unit cost and quality. To measure throughput, put in more items than are processed concurrently; with fewer you only see the latency of single items.
- Freeze the targets once (`--target`). Counting again shifts the batch boundaries. If the frozen count differs from the approved count by more than 5%, the script returns `멈춤`. A smaller difference does not stop the run, but the approval named a count: put the approved count, the frozen count and what the difference costs at the top of the next report to the person.
- A step the main run needs from a person (an approval button, a login) can fall after the person has left, because the trial has to finish first. If the agent can cancel a running job, have the person take that step while still there and take the first items of the main run as the trial: place the person's step before the trial in the progress file, close the trial when its count is recorded, and cancel the job if the script returns `멈춤` or a quality bar is missed. Put this in the first question, together with what a cancelled start costs. If the agent cannot cancel, the trial runs in this window and the main run waits for the person.
- Measure throughput from the records: the recorded count divided by the time between the first and the last record. Give it as `--per-sec` when closing the trial and the script checks whether the rest fits into the remaining windows.
- In batch jobs that price cached input lower, the trial's unit cost comes out higher than the main run's, because a small batch runs on a colder cache. The full amount at that unit cost is therefore an estimate on the generous side. A cost estimate printed by a tool is scaled up from a few samples in the same way: read it as an upper bound only. For work without a cache this reasoning does not hold.

## 4. While it runs

After approval the run does not ask; it keeps showing how far it is. At every change of step, and at every check interval during the trial and the main run, post the output of `tick` unedited.

```text
5/6 본 실행 [█████████░] 94% (1,737,800 / 1,836,500건)
$2,085 / 상한 $3,400, 남은 시간 약 36분, 구간 끝까지 5시간 10분 (03-04 06:00)
판정: 계속
```

- Do not hold the session while waiting. Launch the run detached with its log in a file, then wake at each check interval and count.
- `--done` takes the number of items actually recorded under this label, not the processed count the job reports.
- The first line of a step that counts nothing is its number and name only. Remaining time comes from the speed since the previous check, so the first check shows none. A third line gives the items a finished trial left unrecorded (until the recorded count reaches the trial's `upto`) and the items excluded so far.

| Verdict (`판정`) | Exit code | What to do |
|---|---|---|
| `계속` | 0 | Go to the step on the `다음:` line of `status`. If it is a person's step, tell them what to do and when, and do the work that does not depend on it first |
| `끝남` | 0 | Send the closing report |
| `대기` | 1 | The step runs only inside a window and it is outside one now. Stop what is running and resume at the time on the `대기:` line. This was settled at the start; do not ask again |
| `멈춤` | 1 | Stop right there. The `멈춤 조건:` line gives the criterion that was hit and the measured value |
| `어긋남` | 2 | Do not go to the next step. If the `어긋남:` line says `끊김`, follow section 5; if `건수`, section 6. If it says `끝남 기록`, check that step for real and record it again with `tick` |
| none | 3 | The command or the progress file could not be read; stderr says why. Follow "Exit 3" in `references/progress-file.md` |

On `멈춤`, report the `tick` output with the possible next moves under it, and wait. For each move give its cost in money and time and what it leaves behind.

- A condition changes only when the person changes it and approves again. Then write the new value and the new approval time into `contract` and resume.
- If spending is projected to exceed the cap, end the run and cancel the running jobs before reporting.
- If the agent has no means to stop the run, a person has to stop it. Fix a time for that (30 minutes before the window ends, for example) and put it in the first question.
- When the run has to stop for a reason the script cannot see, record it with `--state 멈춤 --evidence "<reason>"`: independent verification reported a defect, the login expired, a bar added for this job was missed, an expected discount was not applied, or an action that was not approved at the start became necessary. When it is resolved, set the step back with `--state 진행`.

## 5. Resuming after an interruption

- Read `status` first. Redo the steps on the `세션마다 다시:` line and resume from the step on the `다음:` line. Do not redo a step that is `끝남`.
- `끊김` means the last record of a step in `진행` is older than the check interval. Find out whether the run is still going and how many items are recorded, write that with `tick`, then resume.
- Decide whether a step is finished by reading the actual state again. Ask a person what cannot be read. If the state is ambiguous because another run may have left it, stop and ask before touching it: a tool that overwrites does so silently.
- Make everything that creates something outside (submitting a job, creating a ticket, reserving temporary storage) a step of its own, and write the ID of what was created into `--evidence` when closing that step. Without it, a resume creates the same thing again.
- Arrange it so that launching the same command again runs only the remaining items: the query that selects targets leaves out the items already recorded under this label.

## 6. Finished means counted

Some jobs drop failed items without a record and end as complete. Some fail entirely and end as successful. So count.

- Count the items actually recorded under this label. Leave out records with empty content. An output file that exists is not a count. Check as well that no target has two records: with duplicates the count matches even when items are missing.
- A step whose `upto` is `"대상"` becomes `끝남` only when `기록 + 제외 = 대상` (recorded + excluded = target). Otherwise `tick` prints `어긋남: 건수` and does not record the end. Redo the remaining items, or take out the ones that a retry will not fix with `--exclude <count> --why "<reason>"`.
- When the trial is closed, the script counts every item not recorded as a failure and compares that with the quality bar, even if the job reports 0 failures.
- Some wrong values pass a format check (a date such as `2025-11-31`). Check the meaning too.

Put a gate before every step that is hard to reverse (apply, merge, publish). The next step starts only when the gate passed. If it did not pass or could not be run, stop. Only a gate that depends on a tool the run can do without may be declared optional at the start; when that tool is missing, write 「미수행」 ("not performed") in the report and go on.

- Independent verification. Hand the results to a subagent that does not know the context. The request names where the results are and the run label, the settings file, the instruction that every claim is to be verified and that it should try to break them, the places that were wrong before, and the instruction to write nothing. One reported defect stops the run.
- Replay of real input. Run a sample of real input through the real code. State the pass criteria as yes or no (exit code 0, 0 items misclassified). A verification script that dies with an error is a failure too; do not pass it as an environment problem. Take at least 20 samples and at least 3 per type. With fewer than 20 it does not count as passed: write 「보류」 ("on hold"), and the next step may start only if the condition for verifying again is written down with it.
- Consumer check. Run the consumer's own query, unchanged, and see that the values are read. A field that exists does not mean the values flow. If any item is not read, stop. If other stores are built from these results (a read copy, a search index), check that the values arrived there too.

When the main run or the apply step writes to a live system, the compare for that kind of write is in `references/write-kinds.md`, and the handling of a write with no answer in `references/guarded-write.md` (section 5).

## 7. Closing report

```text
이름표: <run_id>
대상 <N>건 = 기록 <N>건 + 제외 <N>건
제외한 까닭: <까닭> <N>건, <까닭> <N>건
비용: <총액>, 건당 <단가>, 상한 <상한> (<확정 | 추정. 확정되는 때>)
검증: 건수 대조 <통과>, 독립 검증 <결함 0건>, 실제 입력 재생 <통과 | 보류>, 받는 쪽 확인 <통과>, <선택으로 둔 관문> <통과 | 미수행>
결과의 분포: <값이 어떻게 나뉘었는지>
사람이 할 일: <누를 것의 정확한 이름과 자리. 없으면 「없음」>
치운 것과 남긴 것: <지운 임시 자료, 뒤에 다시 확인하도록 걸어 둔 것>
```

- The `검증` (verification) line lists only the gates this run had.
- The amount actually billed settles late. Until then write `추정` (estimate) and schedule a re-check for when it settles.
- Delete the temporary inputs and outputs. Unless the place cleans itself, they stay.
- The progress file holds only how far the run got. To keep the decisions and reasons of several days, use the `knowledge-repo` skill.

## 8. The script

```bash
python3 scripts/longrun.py quote --count 전체=1836500 --count 90일=412000 --unit-cost 0.0012 --per-sec 45
python3 scripts/longrun.py status progress.json
python3 scripts/longrun.py tick progress.json --step main --done 1737800 --spent 2085
python3 scripts/longrun.py tick progress.json --step main --done 1831400 --state 끝남 --evidence "기록 1,831,400 + 제외 5,100"
```

The first command prints:

```text
범위 | 건수 | 예상 비용 | 상한 제안(1.5배) | 예상 시간
전체 | 1,836,500건 | $2,204 | $3,306 | 11시간 20분
90일 | 412,000건 | $494 | $742 | 2시간 32분
```

- `quote` prints one line per scope: count, estimated cost, proposed cap (1.5 times) and estimated time. `--unit-cost` is the cost of one item, `--per-sec` the items processed per second. Change the units of money and count with `--money 원` and `--unit 권`. Run it again with the measured values after the trial.
- `status` only reads. It prints the run label, the approval time, the target, the decisions, the step table (`단계 | 누가 | 상태 | 확인`), `세션마다 다시:`, `다음:`, the progress lines and the verdict.
- `tick` writes measured values and the state of a step into the progress file and prints the progress lines and the verdict. `--done` and `--spent` are cumulative for the whole run; they do not start again at 0 when the step changes. `--state` is one of `아직`, `진행`, `끝남`, `멈춤`; `끝남` and `멈춤` need `--evidence`; in any other call the script refuses it. The full list of what to pass at each point is in `references/progress-file.md`.
