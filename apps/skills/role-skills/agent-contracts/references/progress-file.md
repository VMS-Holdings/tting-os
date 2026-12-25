# The progress file

Read this after `references/long-run.md`, when writing the progress file or when `scripts/longrun.py` exits 3.

Write the file after approval. `contract` holds the conditions the person approved: write them as approved, and change them only when the person changes a condition and approves again. `progress` is created and updated by `tick`; do not touch it. After writing the file, read it with `status` and check that it does not exit 3.

Below is the progress file of a run that reclassifies the 1.84 million books of an online bookstore under a new scheme, over two nights.

```json
{
  "contract": {
    "run_id": "book-retag-0302",
    "approved_at": "2026-03-02T09:40:00+09:00",
    "unit": "건",
    "approved_count": 1840000,
    "budget": {"limit": 3400, "unit": "$"},
    "max_fail_rate": 0.02,
    "windows": [
      {"start": "2026-03-02T22:00:00+09:00", "end": "2026-03-03T06:00:00+09:00"},
      {"start": "2026-03-03T22:00:00+09:00", "end": "2026-03-04T06:00:00+09:00"}
    ],
    "check_every_min": 10,
    "decisions": [
      "범위는 전체 기간",
      "구간이 끝나면 멈추고 다음 구간에 잇는다",
      "다 되지 않은 건은 두 번까지 다시 하고, 남으면 기존 분류를 둔다",
      "단가 건당 $0.0012 의 출처는 2월 청구서"
    ],
    "steps": [
      {"id": "preflight", "name": "사전 점검", "who": "에이전트", "every_session": true,
       "check": "실행 계정으로 10건을 돌려 10건 모두 기록된다"},
      {"id": "snapshot", "name": "대상 굳히기", "who": "에이전트",
       "check": "대상 목록을 파일로 굳히고 건수를 셌다"},
      {"id": "trial", "name": "소량 시험", "who": "에이전트", "upto": 10000,
       "check": "실패율 2% 이하, 독립 검증 결함 0건"},
      {"id": "submit", "name": "본 실행 제출", "who": "사람", "when": "03-02 22:10", "in_window": true,
       "check": "제출된 작업의 번호를 받는다"},
      {"id": "main", "name": "본 실행", "who": "에이전트", "upto": "대상", "in_window": true,
       "check": "기록 + 제외 = 대상"},
      {"id": "close", "name": "마감 보고", "who": "에이전트",
       "check": "임시 자료를 지우고 보고를 보냈다"}
    ]
  }
}
```

## Fields of `contract`

An unknown field makes the script exit 3, because a misspelled field name would otherwise run with that condition missing.

| Field | Meaning | If left out |
|---|---|---|
| `run_id` | The run label: the name that picks out the records this run left | Exit 3 |
| `approved_at` | When approval was given | Exit 3 |
| `steps` | The list of steps. The order written is the order done | Exit 3 |
| `unit` | The unit the targets are counted in | `건` |
| `approved_count` | The target count shown when approval was given | The frozen count is not compared with it |
| `budget` | `limit` is the budget cap, `unit` the unit of money (`$` if absent) | The budget is not checked |
| `max_fail_rate` | The failure-rate bar. 2% is `0.02` | The failure rate is not checked |
| `windows` | `start` and `end` of each window in which the run may go, earliest first. Leave it out if it was decided to run past the window. The script then does not check that the run starts inside a window, so write the start time into the `check` of the step that starts it | Windows and time are not checked |
| `check_every_min` | The check interval in minutes | `10` |
| `decisions` | Decisions that are not numbers. `status` prints each as `정한 것:` | Nothing is printed |

Write times as ISO 8601 with the time zone. Without a zone the time is read in this machine's zone.

## Fields of a step

| Field | Meaning |
|---|---|
| `id` | The short name given to `--step`. No two steps share one |
| `name` | The name printed in the progress line and in the step table |
| `who` | `에이전트` or `사람` |
| `check` | The condition for calling the step finished. Write something that can be checked by running it |
| `when` | When the person will do it. Printed as written in the step table and on the `다음:` line |
| `upto` | The cumulative count that has to be recorded under this label when the step ends. A number for the small trial; `"대상"` for the step that does all targets. Leave it out for a step that counts nothing |
| `in_window` | `true` for a step that runs only inside a window. If `windows` is written, at least one step has it |
| `every_session` | `true` for a step repeated whenever the session changes. `status` prints it under `세션마다 다시:` |

## What to pass to `tick`

`--step` takes the `id` of the step or its number (from 1).

| When | Pass |
|---|---|
| A step that counts nothing is finished | `--state 끝남 --evidence "<what was checked>"` |
| The targets are frozen | `--target <count> --state 끝남 --evidence "<where they are frozen>"` |
| A check interval has come | `--done <recorded count> --spent <money spent>` |
| The small trial is finished | `--done <recorded count> --spent <money spent> --per-sec <measured throughput> --state 끝남 --evidence "<what was checked>"` |
| Items that a retry will not fix are taken out | `--exclude <count> --why "<reason>"` |
| All targets are finished | `--done <recorded count> --state 끝남 --evidence "<the counting query and its result>"` |
| The run stops for a reason the script cannot see | `--state 멈춤 --evidence "<reason>"` |
| The reason is resolved and the run resumes | `--state 진행` |

- A step moves from `아직` to `진행` when it first receives a measured value.
- A step with `upto` becomes `끝남` only when `--done` is passed with it. If more is recorded than `upto`, the end is not recorded.
- `--target` is accepted once. Passing a different value later exits 3.
- `--evidence` is passed only with `끝남` and `멈춤`.
- A call that exits 3 does not change the progress file.

## The lines above the verdict

| Line | Printed when |
|---|---|
| `멈춤 조건: 예산` | Spending is over the cap, or doing all targets at the unit cost so far (money spent / recorded count) would go over it |
| `멈춤 조건: 실패율` | A step with a numeric `upto` (the small trial) is finished, and the share of that number that was not recorded is over the bar |
| `멈춤 조건: 대상 건수` | The frozen count differs from the approved count by more than 5% |
| `멈춤 조건: 시간` | At the throughput measured with `--per-sec`, the remaining items take longer than all remaining windows together. Checked only before the step whose `upto` is `"대상"` starts. After that the run stops where the window ends |
| `멈춤 조건: 구간` | A window-only step is next or in `진행`, and the last window is over |
| `멈춤 조건: <N>단계 「<이름>」 멈춤` | That step was recorded with `--state 멈춤` |
| `대기:` | A window-only step is next or in `진행`, it is outside a window now, and a later window remains |
| `어긋남: 건수` | The step whose `upto` is `"대상"` is being closed and recorded + excluded differs from the target. Or more is recorded than the `upto` of the step in `진행`: another run used the same label, or records were counted twice |
| `어긋남: 끊김` | Printed by `status` only. An agent's step is in `진행` and its last record is older than the check interval |
| `어긋남: 끝남 기록` | A step that is `끝남` has nothing written as checked. The file was edited by hand |

When several apply, the verdict is the first of `어긋남`, `멈춤`, `대기`.

## Exit 3

The text on stderr gives the reason. If a field name or a value is wrong, fix `contract`. `진행표가 JSON 이 아니다` and `진행표의 모양이 맞지 않다` are traces of someone editing the file by hand. If it is not clear what to fix, do not write a new file with made-up conditions. Tell the user, have the approved conditions confirmed again, write `contract` from that, then count the actual state of each step again and fill it in with `tick`.
