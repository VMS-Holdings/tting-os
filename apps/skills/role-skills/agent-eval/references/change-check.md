# Checking the effect of a change

Before deploy, find out whether a change to a prompt, tool, model or parameter solved its problem and whether it made anything else worse.

## Steps

| Step | What happens | Stop and get from the person |
|---|---|---|
| 1. Problem and hypothesis | Pick one problem. Write which of prompt, tool, model or parameter changes, and every part the change touches | Problem, hypothesis, what changes |
| 2. Sets | Settle the target set and the regression set, and write the pass criteria for each | Selection conditions, counts, pass criteria |
| 3. Rubric | Settle the axes and what each label means | Rubric |
| 4. Run | Run the version before the change and the changed version on the same cases, and label both | |
| 5. Transitions | Count the transitions per set with `scripts/compare_runs.py` | |
| 6. Human review | A person looks at every case | The person's verdicts |
| 7. Decision | Compare with the pass criteria; the person decides pass or not, and deploys | Pass or not, deploy |
| 8. Re-measure | After deploy, measure again with the same rubric | |

A step does not start while the person still owes something to the step before it.

## Sets

- The target set (`고칠 묶음`; `target` in the CSV) holds 50 to 70 cases where the problem shows, newly drawn for this change, each with its expected behaviour written down.
- The regression set (`회귀 묶음`; `regression` in the CSV) holds cases that must stay as they are. Keep one standard set and use it again for every change. For each change, mark the cases close to it `adjacent` and the others `unrelated`, in a column other than `set`: `scripts/compare_runs.py` accepts only `target` and `regression` in `set` and does not count the mark. The mark is for the person, who looks at the adjacent cases first when something got worse.
- The two sets share no case, and no case is swapped once the sets are settled.
- Pass criteria are written per set, before the run. If a run was made without them, the report's `묶음` section says so.
- How the sets are collected, how large the regression set is and when to send a set back: `references/eval-set.md`.

## Versions and runs

- Do not edit the original configuration that several people change and deploy together: a half-done change can ride out on someone else's deploy. Work on a copy. The state before the change is `v1 baseline`, the change is `v2 cand-1`. The report calls a version `판`.
- A further revision is `v3 cand-2`, compared with the same `v1` results. `v1` is not run again for each candidate. The exception is a set with cases that call live search: run `v1` again on the day `v3` runs, or the change in the search results reads as the effect of the change.
- When the cases are replayed against the target, `references/eval-set.md` says which tool calls are replaced with mocks, how mocks are loaded on each turn, and when a run can be trusted.
- On the first run, open one response and check three things: the change is really in effect, the mock response (`가짜 응답`) was used, no call was blocked. If a call was blocked, correct the classification of the calls to mock.
- The rubric keeps the axes that were used to size the problem, and adds whether the problem behaviour occurred (a pattern in tool calls or in the response) and latency. The label shows whether a case changed; the reason shows why.

## Transitions

Put the labels of each version in a CSV with the columns `case_id`, `set` and one label column per axis.

```bash
python3 scripts/compare_runs.py v1.csv v2.csv --target-axis <axis> --out cases.csv
```

`--target-axis` names the axis that defines the problem of the target set. `--problem` lists the labels that count as "reproduced in v1" (default `LOW`; `LOW,MEDIUM` is allowed).

| Where | Transition | Meaning |
|---|---|---|
| Target set, problem axis | `재현안됨` | v1 did not show the problem label. The case leaves the denominator of `해소` |
| | `해소` | v2 is `HIGH` |
| | `부분해소` | v2 is higher than v1 but not `HIGH` |
| | `미해소` | v2 is the same as v1 or lower |
| Other axes of the target set, every axis of the regression set | `동등` `악화` `개선(플래그)` | v2 is the same as v1, lower, higher |
| Anywhere | `판정불가` | One side has no label. The case leaves the denominator of `해소` but stays in those of `재현` and `동등` |

- A target-set case whose other axis is `악화` is listed separately as a side effect (`부작용`).
- In the regression set an improvement is a flag too. Something moved that nobody aimed at, so a person looks.
- A regression-set case counts once, under its worst transition over the axes. From worst: `악화`, `판정불가`, `개선(플래그)`, `동등`.
- To count by the person's verdicts, add a column `<axis>__human` to the input CSVs and run again. Where it is filled, that value replaces the model's label.
- The script prints one block per set (`## 고칠 묶음`, `## 회귀 묶음`) and a table of transitions per axis (`## 축별 전이`). It gives no figure for both sets together, and neither does the report. Cases found in only one file are not counted and are listed.
- `--out` writes one row per case: `case_id`, `set`, then `<axis>@v1`, `<axis>@v2` and `<axis>@전이` for each axis, then `전이`, `부작용 축`, and the empty columns `사람 판정` and `사유`.

## Human review and decision

- A person looks at every case, one row per case. Take the table written by `--out` and add the responses of both versions:

  `사례 | 묶음 | v1 응답 | v2 응답 | 축별 모델 라벨 | 축별 사람 판정 | 사유 | 전이`

- The reasons found in review produce the next candidate, and the work repeats from the run. Keep the result of every round separately.
- On a pass, carry the change into the original, get the user's approval, then deploy. Write down the way back (the number of the previous version).
- Measure again 3 days and 7 days after deploy with the same rubric: latency, no-response, satisfaction, cost and log verdicts. The distribution of real use and real latency cannot be known from a comparison before deploy. The work is finished only when this re-measurement is scheduled in the document. Its result is where the next diagnosis starts.

## When wording changes

The numbers in parentheses come from the past cases behind each rule, not from the user's set, and are not quoted to the user as evidence.

- Editing one line of wording also moves verdicts it was not aimed at (in a 143-case set the 2 intended cases were fixed and 5 unrelated ones turned wrong). Run again before deploy.
- Run with the model that will be deployed. The same rule works differently per model (a small model: 48 fixed and 48 flipped; a large model: 26 more correct).
- The effect of a change is the set of verdicts that differ when the same input is run with the same model before and after the change.
- Some steps give a different verdict when the same input is simply run again (100 cases run again: 76% the same). Keep the result of an unchanged re-run as the baseline the change is compared with.
- If the set has answers, report per pair (wrong value → right value) the fixed rate (earlier wrong, now right) and the broken rate (earlier right, now wrong).
- When the model's verdict and the answer disagree, check the answer label for an error first (5 of the 13 answers of one category changed on re-review).
- A changed prompt does not change the values of items already processed. Applying the cases a person corrected to the production values is a separate overwrite. Before applying it, show the list of affected items to a person and get confirmation.

## Report

One document. Each round adds a section under `결과`; earlier rounds stay as they are. The lines `고칠 묶음` and `회귀 묶음` take the figures as `scripts/compare_runs.py` prints them (`해소 31/52 (60%)`).

```markdown
## 요약
결론 3~5줄. 수치로, 묶음별로 나눠서.

## 문제와 가설
- 문제: 라벨 조건과 크기(건수, 비율)
- 가설: 무엇을 바꾸면 무엇이 달라지는가
- 바꾸는 것: 프롬프트 / 도구 / 모델 / 파라미터, 닿는 부분

## 묶음
뽑은 조건, 건수, 실행 전에 적은 통과 기준

## 기준
축 이름, 정의, HIGH / MEDIUM / LOW 의 기준, 사유 코드, 판정한 주체

## 결과
### 1회차: v1 baseline 대 v2 cand-1
- 변경 내용
- 고칠 묶음: 재현 __/__, 해소 __/재현, 부분해소 __, 미해소 __, 부작용 __
- 회귀 묶음: 동등 __, 악화 __, 개선(플래그) __, 지연 중앙값 v1 __초 → v2 __초, 비용 __
- 사람 검수: 전부 __건, 모델과의 일치율 축별 __%
- 관찰과 다음 변경

## 결정
통과 여부, 근거, 배포한 판, 되돌릴 경로

## 배포 뒤 재측정
시점(배포 3일 뒤, 7일 뒤)과 볼 것

## 빈칸
평가하며 우회한 도구의 빈칸
```
