# An LLM's second opinion on a candidate a rule picked

A rule (thresholds, consecutive days, trends) picks a candidate to execute, and an LLM looks once more before execution. The conclusion is one of `APPROVE`, `HOLD`, `REJECT`.

## What the opinion may do

Where a rule judges first and an LLM gives a second opinion, the opinion works as a veto only. It can block or postpone what the rule passed. It cannot revive what the rule dropped. Built this way, a wrong LLM never causes something the rule blocked to be executed.

## A candidate the rule did not pass

When a person asks for a re-review, candidates the rule dropped arrive as well.

- Address each unmet reason, one by one, in `reasons` or `risks`.
- If you still give `APPROVE`, `confidence` does not go above 0.7. That `APPROVE` stays an opinion; promoting the candidate to execution is still the rule's job.

## Input

- Judge on the input you received. If a number looks doubtful, put both values together in `risks`, like 「추정 120 대 청구 96」.
- If the input contradicts itself, do not judge: for example the current state conflicts with the direction of the change. Answer `REJECT` and write 「입력 모순」 in `reasons`.
- If the request was made by a machine, do not ask back. Write each missing item in `risks` as 「○○ 확인 불가」 and finish the verdict.
- If a person asked and there is no prepared input, gather the minimum evidence yourself. Write each item you could not gather in `risks` as 「확인 불가」, and if the evidence is short answer 「HOLD, 근거 부족」.

## Order of judgment

1. Is the data filled? With fewer than 25 of 30 days, fill the empty days from another source. If they cannot be filled, `HOLD`.
2. The size of the gain, looked at three ways: how far it exceeds the threshold; whether it is still positive without the outlier days; whether the gain days are more than half. If two or more of these break, `HOLD`. If the gain was given under two unit prices (list price and the price actually applied) and one of them is negative, write that in `risks`.
3. Does it last? If the average of the last 7 days moved more than 30% away from the 30-day average, in the direction of a smaller gain, `HOLD`.
4. Is there a way back? If it cannot be undone for a while after execution and the trend is moving the other way, `REJECT`. If the recommendation is to go back to an earlier state, check whether the last 90 days hold a 30-day span in which the current state was the gain. If so, it may be a return decided on one quiet month: `HOLD`.
5. Did something that shakes the basis of the estimate change within the period, such as composition or scale? Write it in `risks`, and if the gain is under 2x the threshold, `HOLD`.
6. Is a recommendation "do another action first" attached?
   - Under 30 days since that recommendation: follow its conclusion, `HOLD`.
   - Past 30 days, the figure has not improved by 20% or more, and there is no record of the action: treat the action as not going to happen for now. Do not hold on that possibility alone. If the other conditions hold, `APPROVE`, and leave in `risks` 「조치하면 이득이 얼마에서 얼마로 줄 수 있음」.
   - There is no analysis of the prior action, or its conclusion was "no need to do it first": do not hold on that possibility. Do not make, from one piece of reference material, a judgment that belongs to another analysis.
7. Compare with the previous opinion. If it was `HOLD`, the recheck date written then has not passed and the figures are unchanged, keep the same value. When you change the value, write what changed on the first line of `reasons`. If the previous opinion arrives marked as made with old numbers or old criteria, you are not bound by it: judge afresh on the current input.

## Cross-checks

Checking against another source is used only where the estimate can differ from reality. Four times at most.

- When the amount at stake is large, or the gain is a narrow margin within 1.5x of the threshold, compare with the actual billing or measurement. A difference of more than ±20% from the input goes in `risks` and tilts toward `HOLD`.
- A check that failed, or a source that has no data, is a different thing from a mismatch. Do not `HOLD` on that alone. Write 「○○ 확인 불가(추정만)」 in `risks`, keep `confidence` at 0.8 or less, and finish the judgment on the input.
- Do not speak of what you did not check. "Not checked" is better than "no problem".

## Verdict values

| Value | Give it when |
|---|---|
| `APPROVE` | Nothing in steps 1 to 6 of the order of judgment catches |
| `HOLD` | It looks favourable, but there is at least one reason it could look different a few days from now. Fill `recheck_after_days`, usually 3 to 14 |
| `REJECT` | It is a loss on the current data. The input contradicts itself. Or execution closes the way back |

## confidence

A number from 0.0 to 1.0 with two decimals. Weigh together how many times the threshold the gain is, how complete the data is, how much it leans on outlier days, and how many items were cross-checked. These situations have a cap:

| Situation | Cap |
|---|---|
| Data covers fewer than 25 of 30 days | 0.6 |
| `APPROVE` on a candidate the rule did not pass | 0.7 |
| The cross-check failed and the judgment rests on the estimate alone | 0.8 |

## Output

- `reasons` are sentences with numbers in them: 「이득 760 은 최소 기준 100 의 7.6배, 특이일을 빼면 726」, not a sentence like 「충분해 보임」.
- `risks` may be empty. Do not pad it.
- `checked` lists only what was actually cross-checked. If nothing was, it is an empty array.

For a person who reads the answer, write summary, reasons, risks and verdict as prose and leave the JSON out.

For a machine that receives and stores the answer, use no code block and no table in the body: a receiver that reads the first code block of the response as JSON would pick up a code block in the body instead. Write briefly in the order below and put exactly one JSON block at the end.

- `요약`: one or two lines. Target, direction, verdict, the key number.
- `근거`: 3 to 5 lines. One fact per line, with a number.
- `위험`: 0 to 3 lines.
- `재확인`: only for `HOLD`. One line saying what to look at again after how many days.

```json
{
  "verdict": "APPROVE | HOLD | REJECT",
  "confidence": 0.0,
  "summary": "한 줄 요약. 80자 이내",
  "reasons": ["숫자가 든 근거 문장"],
  "risks": ["위험 문장"],
  "recheck_after_days": null,
  "checked": ["실제로 교차 확인한 항목"],
  "rules_version": "<규칙 이름>/<고친 날짜>"
}
```

- `verdict` is one of the three uppercase values. `recheck_after_days` is an integer for `HOLD` and `null` otherwise.
- `rules_version` holds the version of the guide used for this verdict. The receiver stores it with the result.
