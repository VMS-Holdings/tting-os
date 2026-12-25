# Designing an A/B experiment

An effect measured where it cannot be detected ends the experiment without a conclusion. So before a run, answer one thing first: can this experiment reach a verdict? "Do not run it" is a normal result.

## Arithmetic

```bash
# smallest detectable difference; with --expected it also says whether the experiment is worth running
python3 scripts/ab_calc.py mde --base 0.20 --eligible 2000 --reach 0.30 --share 0.5 --expected 0.03
# the same from a per-group sample; two numbers when the groups differ in size
python3 scripts/ab_calc.py mde --base 0.20 --n 300:2700 --expected 0.03
# per-group sample needed to detect a difference, and the days it takes
python3 scripts/ab_calc.py size --base 0.20 --mde 0.03 --per-day 40
```

Give either `--n`, a per-group sample that already includes reach, or the three of `--eligible` (nominal audience), `--reach` and `--share` (one group's share of the split); the script multiplies the three. A rate is written 0.2 or 20%. `--expected` and `--mde` are differences in points: 0.03 is 3%p.

## Eight items

Fill them in order. While one is empty, the experiment does not start.

| Item | What to write | If left empty |
|---|---|---|
| `가설` (hypothesis) | What is changed, which metric moves in which direction by how much, and the mechanism | Any result gets an explanation afterwards |
| `바꾸는 것` (what changes) | What users actually see in each arm, the control included | Two things change together and the cause cannot be separated |
| `재는 것` (what is measured) | Numerator event, denominator, unit, attribution window | 「전환율」 splits into three and the favorable one is picked afterwards |
| `같아야 하는 조건` (what must be equal) | The user mix and the outside conditions that have to match across groups | A difference in group composition produces the result |
| `집단 나누기` (assignment) | The rule for splitting (random or not) and the split ratio | Things shown one after another are mistaken for an A/B |
| `현재 수준과 목표 수준` (current and target level) | A baseline measured over a period fixed in advance, its spread, the target level, the effect expected from this experiment | A baseline chosen afterwards means choosing your own result |
| `표본 수` (sample size) | The per-group sample, fixed before the start | Someone peeks and stops when it looks good |
| `기간` (duration) | Days computed back from the sample size, and the verdict date | A duration fixed first leaves power to chance |

Current and target level, sample size and duration are written into the design document before the start. A value set after the start is a justification fitted to the result. For a change that is hard to undo, write there too a stricter adoption threshold and its reason: |z| 1.64 (one-sided 5%) suits copy and other changes that are cheap to undo and tested again and again, not a change whose wrong adoption stays.

## Gates before the start

With all eight filled, a design that fails any one of these five is not run.

1. `도달` (reach): do the people selected actually arrive at the screen where the treatment shows? The sample is the nominal audience times the reach rate. If the reach of that screen was never measured, measure reach first. A copy test on a message that 1.5% of recipients open never reaches the other 98.5%.
2. `검정력` (power): if the MDE from `scripts/ab_calc.py mde` is larger than the expected effect, do not run. Judge a proposal to enlarge the sample by one question: does it bring the MDE under the expected effect? Twice the sample only shrinks the MDE to 0.71 times; halving it takes four times the sample. An MDE that falls from 7.5%p to 5.3%p still gives no verdict when the expected effect is 3%p, and then the reason for the change has to be something other than the sample.
3. `세그먼트` (segments): first pull the audience's composition by the attributes whose baselines differ widely. If one segment is over 70%, this is in effect that segment's experiment: to pass, split the metric by segment in the design, or change the audience. Pooling segments that move in opposite directions buries the smaller one (−1.94%p and +8.16%p pooled to −1.51%p and were read as no change).
4. `동시성` (concurrency): are the groups split at random over the same period? What SKILL.md ("Fact and guess") lists as observational is not an A/B. To go ahead with it anyway, write 「A/B 아님」 in the design document.
5. `안전` (safety): does the control group lose something by not getting the treatment? The default control is "keep the current version". If a control that shows nothing is needed, make it smaller and shorter and write the reason.

The conclusion is one of three.

| Conclusion | When |
|---|---|
| `진행` (go) | All eight items are filled and all five gates are passed |
| `먼저 채울 것이 있음` (fill first) | An item is empty, or a value that decides a gate, such as reach or the baseline, has not been measured |
| `하지 않음` (do not run) | A gate fails with its values in. If a changed design could pass, write that as the next step |

If a gate that already has its values fails, the conclusion is `하지 않음` even when other items are empty: filling them will not open that gate.

## Output

```
결론: 진행 | 먼저 채울 것이 있음 | 하지 않음
까닭과 다음에 할 일: <하지 않을 때는 무엇을 먼저 재거나 바꾸면 되는지>
설계 여덟 항목: 항목 | 내용 | 빈 곳과 그 탓에 생길 일
착수 전 관문: 관문 | 통과, 걸림, 재지 않음 | 근거 수치
```

The last two lines are tables with those columns: one row per item (content, what is missing and what that will cause) and one row per gate (`통과` passed, `걸림` failed, `재지 않음` not measured, with the figure that decides it).

## Filling each item

Write each in a form that can be copied into the design document.

### `가설`

Write it as 「<바꾸는 것>을 <안>으로 바꾸면 <재는 것>이 <방향과 크기>로 변한다. <작동 원리> 때문이다.」

When two mechanisms explain the same data, telling them apart becomes the purpose of the experiment. "The first notification went out at a good time" and "whatever notification comes first wins" explain the same result. To separate them, add a group whose first notification is moved in time: if it repeats the original first notification's result, order is the cause; if it does not, timing is.

### `바꾸는 것`

- Describe each arm by what the user sees, not by an internal setting name.
- One change per experiment. Do not lengthen the exposure period and change the copy together.
- Write the control too: not "nothing", but 「현행: 구독 만료 30일 전부터 하단 안내, 7일 전부터 전체 화면 안내」.
- A metric of an element that exists in only one arm cannot be the thing measured. The click rate of a button present in one arm came out at −44% (p=0.003), which followed from removing the button. Define the metric by the behavior: 「제출 시도 = 버튼으로 제출 + 창에서 제출」.

### `재는 것`

| Write | Default |
|---|---|
| Numerator event | The event that means success, by its documented meaning and not by its name |
| Denominator | Users exposed or entered whose attribution window has closed |
| Unit | Per user; give per session next to it |
| Attribution window | A fixed length from first entry (24 hours, for example) |
| Segment axes | User attributes and states whose baselines differ widely |

- The defaults for the denominator and the window answer the rate defects in SKILL.md ("Define the number first").
- Fix the metric and the test method at design time. Neither changes after the results are seen.
- One experiment is not measured with two definitions. "Noon arrivals with a 2-hour window" and "the whole day with a 24-hour window" gave two different numbers for one test. Fix one definition and recompute the baseline with the same yardstick.
- Check that the metric connects to the business goal. Where funnels differ by user attribute and entry path, a single "funnel conversion rate" cannot be read.
- More reach lowers the conversion rate; the trade is structural. Read a rate together with the head count.

### `같아야 하는 조건`

Only conditions that have actually swung a result are listed.

| Condition | Why |
|---|---|
| User attributes with very different baselines | One step's completion rate was 87% in one group and 49% in another. A different mix swings the whole metric |
| User state | The baseline conversion rate split into 66% and 39% by state |
| Outside sends in the same period | A notification for another purpose went out at 13 times the volume of the regular send and blurred the inflow |
| Day of week | With about 200 users a day, the weekday alone moves the rate by ±5%p |
| App version and platform | Check when the screen is built differently per platform |
| Messages that stay | A message that stays in a chat room or an inbox keeps bringing people in under the old copy. A time filter cannot remove them |

- At design time, pull the composition of the exposed audience by these attributes and states first. A copy test that ended in a draw was explained by its audience: 77–80% of the people exposed belonged to a group that was blocked at the next step.
- Do not use the name of the entry screen as a segment. A 「신규 등록」 screen held 7.6% renewal cases, and a 「갱신」 screen held 31.8% people who needed no renewal. Cut segments by the user's state value.

### `집단 나누기`

- Write whether the split is random or follows an existing attribute (signup period, region). A split by attribute is treated as an observational comparison.
- 50:50 is the default. When risk calls for a small treatment group (10:90), enter both samples and compute the MDE again (`--n 300:2700`).
- Random means random with the conditions above under control. A convenient split such as odd and even member numbers carries hidden correlations.
- An A/A test (both groups see the same thing) before and after the experiment shows whether assignment is sound. The smaller the sample, the more it is worth.
- Check that the assignment value is stamped on the first-contact event. If it is only on later events and the group mix comes out skewed, a failed assignment cannot be told from unequal exposure. Ask at design time for the value on the entry event too.
- Stimuli given to one person in sequence: the first takes everyone who would respond, and the second is left with a denominator of people the first did not move, which is a built-in handicap. To use this structure, go back to the first stimulus (A-B-A) and check for sampling error. A split over the same period is still a wrong design if nobody examined how it was split.

### `현재 수준과 목표 수준`

- Fix the baseline period first and look at the value afterwards. Depending on the period chosen, the same performance has differed by more than a factor of two.
- Write the baseline's spread (standard deviation) too. With the mean alone, a value inside the usual range is read as an effect.
- The expected effect is the lift expected from this experiment. The target level is the value at which experimenting ends. For an experiment meant to reach the target in one round, the expected effect is the target level minus the current level.
- Take the expected effect from past results of similar treatments. In funnels whose baseline conversion is in the tens of percent, changing only the copy of a screen or a prompt has given 0 to 3%p, most often no change. Design a copy test in such a funnel for an MDE of 2 to 3%p; with a larger MDE it nearly always ends in a draw. Do not carry these values over to metrics whose baseline is under 10%, such as click-through rate.

### `표본 수`

The sample is not the number of people selected. It goes wrong in three places.

1. The nominal audience is used as the sample. Not everyone selected arrives at the screen: `집단당 표본 = 명목 대상자 × 도달률 × 배분 비율` (`mde --eligible --reach --share`). Measure reach and active rate again for each experiment. 「활성」 (active) is written with its definition (which action, within how many days); a changed definition moves the value more than twofold.
2. Only the people inside the exposure window today are counted. If the condition is "within W days of a reference date (expiry, reservation)" and the experiment runs T days, the eligible are everyone whose reference date falls within the next W+T days. Counting only those inside the window now overstates what a wider window gains: twice the window, with T equal to W, gives 1.5 times the eligible.
3. The audience is assumed to be even across dates. When volume piles up on certain dates, whether those dates fall inside decides the sample more than the window's length does. For an audience of about 200 a day that becomes 4,000 to 8,000 from one date on, twice the window changed the sample by 6%. Plot the audience by day before computing the sample.

- Take the number from `scripts/ab_calc.py size`.
- A/B finds the best option inside the given conditions. If the conditions are poor, the best arm's effect is small too: with reach at 27%, the ceiling is 27% however the copy is polished. Fixing reach has had more than ten times the effect of fixing conversion. When reach is blocked, building a record of who opened the message may have to come before any copy test.

### `기간`

- Compute it back from the sample size (`size --per-day`).
- An experiment with an exposure window is tied to the window's length: seeing users who received the full W-day treatment takes at least W days.
- The verdict date is the day the last subject's metric becomes final, not the day the experiment starts or ends. A metric that becomes final on an outside schedule (expiry, reservation date) is not judged sooner by starting exposure earlier; that only makes the treatment stronger.
- Include at least one whole week, so that weekdays weigh evenly.
- Fix the verdict date before the start. Look at the metric every day; judge on that day only.
