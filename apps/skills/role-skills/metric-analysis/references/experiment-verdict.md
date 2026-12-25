# Judging an A/B result

Adoption and termination are two questions with different criteria. Answer them one after the other: a single "it won" does not settle both.

## Order

1. Align the inputs. Match each arm in the result to an arm in the design and identify the control. The control is the default at the start of this round; today's default may already have been changed by an earlier verdict, so do not use it. If the arms do not match, judge with what is there and say so. An arm missing from the result goes in as `--variant 0/0`: that it had no exposure is information the verdict uses.
2. Build the table with `scripts/ab_calc.py ztest`. Compare arms of the same round only: not with a statistic counted on another basis (events against unique users), and not with a rate from another experiment. If the experiment tool's figures disagree with your own count, settle that first with `references/measurement-ledger.md` ("Two sources disagree").
3. Go through "Checks before the verdict". Each thing caught gets one line under `걸린 것` in the output.
4. Read every earlier round: results, verdicts, summaries. The number of rounds and the conclusions so far are the grounds for `대조안으로 종료`. If the same audience has a history of four or more arms all confined to a narrow band (four copies, all between 0.35% and 0.77%) and every arm of this round is `오차 안`, choose `대조안으로 종료` without waiting for two rounds in a row.
5. Decide adoption.
6. Decide termination.
7. Write the summary.

```bash
# each variant against the control; a value is conversions/sample
python3 scripts/ab_calc.py ztest --control 124/40120 --variant 183/39870 --variant 96/18900
# 0/0 for an arm with no exposure; --names labels the arms, control first
python3 scripts/ab_calc.py ztest --control 124/40120 --variant 183/39870 --variant 0/0 --names 대조안,마감,금액
```

## Checks before the verdict

Does the comparison hold?

| Look at | If caught |
|---|---|
| Were the groups split at random over the same period? | For what SKILL.md ("Fact and guess") lists as observational, do not use the adoption table. Write 「A/B 아님」 in the `판정` field and say that weekday and audience changes are mixed into the comparison |
| Does an arm's sample lean away from the designed split? | In an evenly split experiment: half of another arm's sample or less. Follow "When the sample leans" |
| Is exactly one element different between the arms? | In a copy test where each arm also has its own image, the effect is copy and image together. Keep the verdict (adopt the higher arm) and write 「이미지가 달라 문구의 효과로 읽을 수 없다」. Do not write 「이 방향의 문구는 통하지 않았다」: the next design would learn the wrong thing |
| Did the experiment cover the whole audience from the time it opened? | The time an experiment opens and the time it reaches the whole audience can differ. A stretch run on partial traffic, mixed in at the same weight as the full stretch, dilutes the result. Check the history of the rollout share and set the period again. If the history cannot be seen, use the time the experiment's settings last changed as a clue |
| Did an outside send or campaign overlap the period? | Filter out the overlapping inflow and recount. If it cannot be filtered, as with messages that stay in an inbox, say so |

Can the metric be trusted?

| Look at | If caught |
|---|---|
| Open attribution windows, a later-step event recorded only from some date, completion counted through one flow | Recount as SKILL.md says ("Define the number first") |
| Is the verdict made after the metric became final? | If the experiment is still running or the metric is not final, attach 「지금까지 기준」 ("as of now") to the verdict. Do not speak of it as finished |
| Was it split by segment? | A pooled value follows the mix. If a segment moves the opposite way, give a table per segment, and do not write "no change" from the pooled value alone |
| Do segment samples differ by tens of times? | The small one's rate has a wide range: 57.6% of 33 people is roughly 40–74%. Until the small side reaches 100 to 200, say nothing about which segment is ahead |
| Was the daily trend looked at? | Novelty, weekday and app errors can make a result. Spread it by day |

Was anything after the click looked at?

| Look at | If caught |
|---|---|
| Clicks are high and conversion after the click collapses | If the conversion rate of those who clicked is half the control's or less, do not adopt that arm |
| The conversion metric says the same as the click | A metric where 90% or more of the people who clicked convert in every arm (arrival on the landing screen, for example) is the click again. Drop it and use another metric. With no other, judge by clicks alone |
| There is no conversion metric | Adopt, and write 「전환 지표가 없어 클릭의 질은 확인하지 못했다」. Do not describe an unmeasured conversion as good. If the copy raises an expectation that is not true (「받지 않은 포인트가 있어요」 when no points were ever issued), write that risk too |

Write these down; they do not change the verdict.

| Look at | Write |
|---|---|
| Could the arm be high because it is new? | The control has already been seen by some users and the new arm is seen for the first time. One copy sent again and again went from 3.6% to 3.0% to 2.8%: being new was worth about 1.3 times. If the adopted arm is less than 1.5 times the control, write this possibility in one line, with that reason |
| Does it contradict the previous round? | If a direction that lost last round wins now, write that a change of season or audience is suspected. Adopt anyway |

## When the sample leans

Find the cause first.

- An arm added in mid-round or pulled early: narrow to the stretch in which that arm was exposed and aggregate it and the control again over that stretch. The comparison can then hold. Experiments that leaned 98:1 and 87:6:6 were all this case.
- Anything else is another experiment outside, or a change in the audience. Draw no conclusion and choose `연장`. If the extension allowance is used up, choose `대조안으로 다음 회차`.
- Either way, write each arm's sample and the cause.

## Adoption: does the difference exceed sampling error?

Decide by the label `ztest` prints. A click rate of 0.3% against 0.4% can be 30 clicks against 40, and chance produces that much.

| \|z\| | Label | Adoption |
|---|---|---|
| 1.96 or more | `확실` (clear) | Adopt if higher than the control |
| 1.64 or more | `차이 있음` (different) | Adopt if higher than the control. Write in the summary that it is borderline |
| 1.0 or more | `방향만 보임` (direction only) | Do not adopt |
| under 1.0 | `오차 안` (within error) | Do not adopt |

- 1.64 is the threshold for changes that are easy to undo and are tested again and again, such as copy. For a change that is hard to undo, set a threshold in the design and compare z with that threshold, not with the label.
- If two arms pass the threshold, adopt the one with the higher rate.
- If the comparison used for adoption includes a group with fewer than 50 conversions, give the grounds in the summary.
- An arm above the target is not adopted while its difference from the control is under the threshold.
- When nothing is adopted, give the MDE with it; `ztest` prints one for every arm whose |z| is under 1.64, and the assumptions once below. Not significant does not mean no effect. If the expected effect is smaller than the MDE, the sample could not have caught it: write 「판정 불가」 (cannot be judged), not 「효과 없음」 (no effect), as with −2%p from a sample whose MDE is ±8%p. That wording describes the effect; the `판정` field still takes one of the five values below.

## Termination: does the experiment end?

The criteria are whether the target level written in the design has been reached, and whether running on is worth it. One win does not end an experiment: 0.30% rising to 0.45% against a target of 0.70% leaves a next round (the experiment run again with other arms).

Give exactly one of five verdicts. With an arm to adopt, it is one of the first two. Without one, go down the last three and take the first that fits. Do not give a conditional verdict such as "adopt if more data confirms it, otherwise next round": uncertainty goes in the summary.

| Verdict | Condition | What follows |
|---|---|---|
| `채택하고 종료` (adopt and end) | The adopted arm reached the target | Make it the default and end |
| `채택하고 다음 회차` (adopt, next round) | The adopted arm is short of the target | Make it the new control and run again with other arms. If it is not promoted, the next round repeats the same comparison |
| `연장` (extend) | Nothing to adopt, and a case under "Extend when" holds | Move the verdict date |
| `대조안으로 종료` (end with the control) | Nothing to adopt, and a case under "End when" holds | Keep the control and end |
| `대조안으로 다음 회차` (control, next round) | Nothing to adopt, and neither of the two above. A first round with untested directions left is usually this | Keep the control and run again with arms in another direction |

Extend when extension allowance is left and one of these holds. An allowance that was never set counts as two.

- An arm is `방향만 보임` above the control, and the sample the extension adds could reach the threshold. `ztest` prints the multiple N at which |z| reaches 1.64 (「표본이 지금의 N배일 때 |z| 가 1.64 에 닿는다」). If N is larger than the sample multiple after the extension, do not extend.
- The control is under the target, and an arm above the target differs from the control by less than the threshold.
- The sample leans away from the designed split, and not because an arm was added or pulled in mid-round ("When the sample leans").

End when one of these holds.

- The control is already at or above the target and no arm is better.
- Two rounds in a row, this one included, adopted nothing.
- Even the full extension allowance leaves the sample short.
- Every arm is far from the target and none differs from another (target 0.7%, every arm under 0.2%). Write in the summary to look at the audience, the landing screen and the exposure slot, not at the element that was changed.
- The previous round's summary already reached the same conclusion.

Also:

- Putting off a conclusion when enough has accumulated is a cost: meanwhile half the users see the worse arm.
- If no target level is written, ask. An experiment run once with no target level is decided by whether the planned sample is full: full with an arm to adopt, `채택하고 종료`; full with none, `대조안으로 종료`; not full, choose between `연장` and `대조안으로 종료`.
- When the sample is short and the choice is between `연장` and `대조안으로 종료`, give reach, the audience left and the time to the threshold as grounds. If the grounds are weak, say that they are weak.
- If the control group loses by not getting the treatment, state the cost of running on, whatever the verdict.

## Output

```
결과 표: <ztest 가 낸 표>
걸린 것: <판정 전 점검에서 걸린 것을 한 줄씩. 없으면 이 줄을 뺀다>
채택: <안의 이름이나 없음>
판정: <다섯 값 가운데 하나. 무작위로 나눈 비교가 못 되면 「A/B 아님」>
요약: <판정의 근거. 한두 문장, 길어도 세 문장>
다음에 시도할 것: <다음 회차로 갈 때>
이 결과가 통하는 조건: <어떤 대상과 시기의 결과인지. 대상 구성이 바뀔 일정이 있으면 그 날짜>
```

Write `요약` (the summary) in one or two sentences, three at most, for a reader who cannot see the table: rates, samples, conversions or z, the distance left to the target, the extensions used. A summary without figures (「후보가 더 좋았다」) is not a summary. On the way to a next round, say what worked and what did not: the next design starts from this summary. What the checks caught goes under `걸린 것`; the summary holds only the grounds of the verdict.

Three summaries, each under its verdict:

```
채택하고 다음 회차
「오늘 마감」 문구가 3.80%(표본 12,350, 전환 469)로 대조안 3.10%(12,400, 384)보다 23% 높고 z=3.02 로 확실해 기본안으로 올린다. 목표 5.0% 에는 못 미쳐 다음 회차로 간다. 마감을 알리는 표현이 통했으니 다음에는 마감에 금액을 더한 문구를 시도한다.

연장
금액을 넣은 문구가 0.644% 로 대조안 0.478% 보다 35% 높지만 이틀 동안 집단당 표본 9,000, 전환 58건 대 43건(z=1.50)이라 아직 정하지 못한다. 표본이 1.2배면 문턱에 닿는데 하루 더 돌리면 1.5배가 되므로 연장한다(연장 1/2회).

대조안으로 종료
두 회차 동안 네 안이 모두 0.2~0.3% 로 대조안과 차이가 없었고 표본은 집단당 3만을 넘었다. 목표 0.70% 와 거리가 멀어 문구보다 대상이나 도착 화면의 문제로 보인다. 대조안을 두고 실험을 끝낸다.
```

## Test method

The test method is fixed in the design. One data set gave p≈0.074 with a pooled z-test and p≈0.037 with a test on daily means. When significance depends on the method, write in the summary that the result is borderline. A metric that compares means, such as counts or amounts, is not computed with `scripts/ab_calc.py`: do not stop at comparing the means, and report the statistic and the p-value of a test suited to that metric.
