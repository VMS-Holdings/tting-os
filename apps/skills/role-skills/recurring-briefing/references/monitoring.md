# Monitoring briefing (`감시 브리핑`)

The same items are queried again every day, and the post flags what is cut off and what left its usual range. Examples use the screens through which shoppers of an online bookstore reach checkout: `search`, `cart`, `reorder`, `home_banner`, `coupon_box`.

A run goes: pre-flight checks, query on a grid, verdict by script, filters, cause of each flagged item, write, alert ledger. The sections follow that order. "Files of a briefing", "Setting thresholds", "Weekly items" and "Adding an item" are what you need to design a briefing or change what it alerts on.

## Files of a briefing

| File | Holds |
|---|---|
| Item list | One line per item |
| Queries | The saved query of each item. Weekly items and unverified drafts go in folders of their own |
| Alert ledger | One line per alert raised ("Alert ledger") |

The item list has these columns.

| Column | Content |
|---|---|
| `항목` (item) | The name passed to `--items`, spelled exactly like the value recorded in the data |
| `주기` (cadence) | `매일` (daily) or `주간` (weekly) |
| `출처` (source) | Where the query lives and which tool runs it. With several sources, running a query through the wrong tool gives a misleading error such as "table not found" |
| `판정` (verdict mode) | One of `밴드`, `정합성`, `생존`, `보기만` ("Setting thresholds") |
| `상태` (status) | `씀` (in use), `조회 방법 없음` (no query yet), `보류` (on hold), `퇴역` (retired) |
| `덧붙임` (notes) | Expected size, the day a definition changed, sub-paths that swing widely by nature, the retirement condition, the name of the original a query was copied from |

A `퇴역` item is not queried. An item to be watched only for a while gets its retirement condition when it is created.

## Pre-flight checks

Three checks come before the main query.

1. Permission. Send one cheap query (`SELECT 1`) per source first. One expired permission takes out every item of that source, and finding out after the main query is too late. On failure write 「○○ 권한 만료. 이 출처의 항목은 이번에 판정 불가」 at the very top of the output and run the other items as usual. Do not hold the whole briefing for a permission. The same goes when it expires mid-run.
2. Cadence. Weekly items run only on their set weekday. On any other day skip them, and do not write that you skipped them. If the user asks to see the weekly ones too, run them whatever the weekday.
3. Changed original. A query copied by hand from a definition someone else maintains (a dashboard dataset, a shared query) has no way of learning that the original changed. Check the original's name and visibility with a cheap metadata query on every run. If it turned private, if its name carries a deprecation mark, or if the name differs from the one on the item list, give that item no verdict. The query may still run for reference, with 「원본이 바뀐 정황이 있어 조회문이 낡았을 수 있다」 above the result. An original was once renamed as deprecated and made private, and stale values went out for more than ten days before anyone noticed. If the team changed the original on purpose, correct the name on the list too, so that it does not trip again the next day.

## Query on a grid

A dead item does not come out as 0. An aggregate returns only the dates and items that had events, so the rows of a dead item are simply gone, and skimming for low values never finds it. Lay a grid of dates × listed items first and join the aggregate onto it, so that a cut-off cell comes out as 0. A cell at 0 is the first thing this briefing reports.

The skeleton below ran on SQLite. Only the way to produce the date series differs between databases.

```sql
WITH RECURSIVE days(d) AS (
  SELECT DATE(:day, '-28 day')
  UNION ALL
  SELECT DATE(d, '+1 day') FROM days WHERE d < :day
),
items(item) AS (                -- names from the item list, never from the data
  VALUES ('search'), ('cart'), ('coupon_box')
),
agg AS (                        -- returns only dates and items that had events
  SELECT DATE(entered_at) AS d, item,
         COUNT(DISTINCT user_id) AS entered,
         COUNT(DISTINCT CASE WHEN paid_at IS NOT NULL THEN user_id END) AS paid
  FROM entries
  WHERE DATE(entered_at) BETWEEN DATE(:day, '-28 day') AND :day
  GROUP BY 1, 2
)
SELECT days.d AS date, items.item,
       COALESCE(agg.entered, 0) AS count,
       COALESCE(agg.paid, 0) AS done
FROM days
CROSS JOIN items
LEFT JOIN agg ON agg.d = days.d AND agg.item = items.item
ORDER BY 1, 2;
```

- Item names come from the item list. Taken from the data, an item that was dead for the whole period drops out of the grid as well.
- The period starts 28 days before the decision day. That yields the 4 same-weekday values.
- The grid also turns a day that was never loaded into 0 for every item. When every item is 0 on one day, check first whether that day's load finished. If it did not, take that day's rows out of the file: the script then sets the day aside instead of raising false alerts.
- Where no grid can be laid, look for the same thing. For an item read from messages, check that the day's message exists. For an axis with dozens of values (detailed entry paths), where a grid would be too large, look for names present in the previous 7 days and absent from the last 7.
- An empty result in a narrow time window: widen the window to the whole day and look once more, since the batch may have run late. Still nothing: walk back over the days to the last one that had a value. A gap of several days has been reported as a one-day accident.
- An item that takes its number out of a sentence in a message goes wrong silently when the format changes. If it cannot be read, or the day has no message, write `조회 실패`.

## Verdict

Export the result as CSV with the columns `date`, `item`, `count`, plus `done` when there is a conversion count.

```
python3 scripts/band_check.py daily.csv --day 2026-11-08 --items search,cart,reorder,home_banner,coupon_box
```

`--day` is the decision day; later rows are dropped as incomplete. `--items` takes the names on the item list, and `--floor` the floors written there ("Setting thresholds"). The script fills missing cells with 0 even when the query had no grid, so a listed item without a single row shows up too. The exception is a day with no row for any item: the query may not have covered that day, so the script names it at the top and leaves it out of the baseline, and weekly totals and ratios that span such a day come out `판정 불가`. If that day is the decision day itself, every item still comes out `끊김`: see whether loading has finished, and only if it has are they all really cut off. The output has a header, then the tables 「규모」 (scale), 「주간 합계」 (weekly totals) and 「비율 (done/count)」 (ratios), then 「덧붙일 줄」 (lines to pass on). Use the script only for values that count something (people, events, sends). A √N band does not fit amounts or averages.

Scale is judged every day. The baseline is the median of the same-weekday values in the 4 weeks before the decision day, and the band is ±2√median, or the item's floor where that is wider.

| Verdict | Meaning | Do |
|---|---|---|
| `끊김` (cut off) | The decision day is 0 while the same-weekday median is above 0. Also an item whose last 7 days are all 0 after earlier values, and a listed item that never had a value | Report it at the very top, with the last day that had a value and for how many days it has been 0 |
| `급감` (plunge) | At or below half the same-weekday median, whatever the band says | Report it at the very top and investigate the cause |
| `밴드 밖` (outside the band) | The difference from the median exceeds the band | Flag it and investigate the cause |
| `정상` (normal) | Within the band | Do not investigate |
| `판정 불가` (no verdict) | Fewer than 3 same-weekday values, or a same-weekday median of 0 while the decision day has a value | Show the value only |

The change from the previous day is shown and never used for the verdict, because two single days both wobble. 41 → 48 is +17%, but with a daily mean of 47.6 that week it is ordinary wobble.

Ratios are judged by the week only: sum the numerators and the denominators of the last 7 days and of the 7 days before, and compare the two. The daily ratio is shown for the trend and not judged. With a ratio of 30–50%, a weekly denominator of 1,000 makes ±4%p between two weeks plain wobble, and 330 makes it ±8%p, so a real gain of 3–5%p shows as wobble for weeks. A screen that went dark or a send that stopped is plain after one day, which is why scale is the part judged daily.

| Verdict | Meaning |
|---|---|
| `밴드 밖` | The two weeks differ by more than twice the standard error, `SE = sqrt(p1(1-p1)/n1 + p2(1-p2)/n2)` |
| `차이 없음` (no difference) | Within that. Write the band width with it, as in `차이 없음(±3.8%p)`, so the reader need not ask how large a change must be to show |
| `표본 작음` (small sample) | One of the weeks has a denominator below 20. Show the numbers and do not read the ratio |
| `판정 불가` | 14 days have not accumulated, a denominator is 0, or a day with no rows is inside. Until 14 days exist, show the cumulative value only |

Report the weekly total as well: the sum of the last 7 days against the sum of the 7 before, with a band of ±2√(sum of the two weeks), or the floor where wider. Both weeks wobble, so both go under the root. A slow decline never trips the daily verdict. Daily verdicts once read `정상` for 4 weeks while 21% drained away.

Read the lines the script appends like this.

| Appended line | How to read it |
|---|---|
| 「기준 구간에 튄 날이 있다」 | Mean and median of the same-weekday values differ by 10% or more. That spike may be today's finding, so pass the line on |
| 「D-7(…) 대비로는 밴드 밖이나 같은 요일 중앙값으로는 정상이다」 | The same day last week was the spike. The verdict follows the median; pass the fact on in one line |
| 「수준이 바뀐 경계 후보」 | A candidate for the day the level changed. Lay out the daily values and confirm it by eye before writing it. The line is not printed when the grid holds a day with no row for any item |
| 「값이 있던 날들 사이에 0 인 날이 있다」 | The item went dead and came back. Check the past posts and the ledger for whether it was reported then |

The baseline is built this way for three reasons.

- Same weekday against same weekday. A 7-day mean erases the weekday, so a Saturday value held against it turns the whole weekday effect into `밴드 밖`.
- Median, not mean. Matching the weekday leaves only 4 baseline values, which one spike moves a lot, while the band covers only the wobble of the decision day itself. An item that ran at 500–600 had one day at 2,690; the 7-day mean became 903.6, and the 563 that followed was wrongly flagged as 「-37.7%」.
- The band starts from chance and is widened only by the item's own record. ±2√N is how far chance alone moves a count, and that is all that small counts and volumes held nearly fixed, such as sends, move: for them the narrow band is the detector. Counts of people in the thousands also move with things like weather and paydays, further than chance, and against a √N band they go `밴드 밖` on ordinary days. Such an item gets a floor read from its own ordinary days ("Setting thresholds").

When a verdict is `밴드 밖`, also say since when. An item flagged at −11.1% for the week turned out, once its daily values were laid out, to have had five briefly high days in the previous week; against the week before that it was −5.4%. Without the boundary it goes out as "an 11% plunge".

## Setting thresholds

Choose the verdict mode by the nature of the value and write it in the `판정` column of the item list.

| Nature of the value | Mode | Why |
|---|---|---|
| A count at a similar level every day | `밴드` (band): same-weekday median ±2√N or the item's floor, and `급감` at half or below | The default |
| Upstream volume above 10,000 a day (notification sends) | `밴드`. Its width stays within ±2%, which makes it the most sensitive detector | A small departure already means something happened to the batch. An entry count in the hundreds has to move about ±10% to be caught |
| A value that only falls or only rises (a target pool being used up) | `정합성` (consistency): do two sources give the same count, is the failure count 0, does the fall from the previous day exceed a set multiple of the usual wobble | A threshold with a fixed number and a same-weekday band both fire every day. A "below N" threshold on a pool that shrank a little each day raised a false alarm five days running. One example in use: −5% from the previous day for a value that usually wobbles ±1.4% |
| A small funnel of a few dozen a day | `생존` (alive): are exposures 0, did 3 or more people look at it (`확인`) with 0 entries, are there 5 or more entries, none still waiting for a result, but 0 completions | At 20–35 a day the daily ratio wobbles ±18–25%p by itself. A cut-off shows in a day however small the scale |
| A breakdown looked at for reference only (dozens of detailed paths) | `보기만` (look only): skim the cells with 5 or more, mainly those whose share changed a lot | With dozens of cells, some cell spikes by chance every day |

- A new threshold is first tried on the past 14 days (SKILL.md, "Rules for every post").
- An item that contains a sub-path which swings widely by nature (±30–50% a day, sometimes several-fold) is judged once more with that share taken out. If that share alone explains the flag, do not flag the item; write one line under the table. Raise the sub-path itself only on a day it is 0. Until you have what drives its swings (a send log, for instance), do not guess at the cause of the variation.
- A level change that was already announced is the new normal. Do not raise it again every day; give it one line under the table. It clears by itself once the baseline window has moved to the new level.
- An item with a large sample has a narrow band (±1.1% at weekly totals of 70,000), which most counts of people overstep in ordinary weeks. When the 14-day trial flags an item on more than 2 ordinary days, give it a floor (`평소 폭`): the farthest, in %, that one of its ordinary days of the past 4 weeks sat from its same-weekday median, leaving out days with a known cause. The weekly total takes the same floor, since ordinary movement is mostly shared by the days of a week. Write it in the item's `덧붙임` and pass it as `--floor item=%`; until the list has one, read it the same way from the values at hand. A volume held nearly fixed, such as sends, keeps the √N band: there a small departure is the news.

## Before trusting a value

Check these before reading a value. Unless the line says otherwise, a value caught here gets no verdict and goes under 「판정 불가」 with the reason.

- Incomplete day. Besides today's row (SKILL.md), the values of the last day or two can still change as late rows load.
- Open window. The denominator of a conversion holds only entries whose wait for a result has ended. Do not read a value that is not final as a decline.
- Upstream volume. For entries that arrive from a notification, also look at entries divided by send volume. Usually send volume is nearly fixed and the count alone gives the same conclusion; on a day when sends changed a lot, only the division separates that share. On a day the send volume could not be read, do not divide by the previous value.
- A day when a send made for another purpose brought people to the same screen. Look at the segment that share is mixed into separately. Do not write such a surge off as 「오염」 (contamination): the entries and completions really happened, they are only kept apart from the outcome you meant to watch.
- Entry screen and target segment are different things. One screen has had 8% and 32% of other segments mixed into it. When you speak of a segment, cut by the segment column.
- A table that records only some paths. "Not in the record" is not "did not happen". A table holding the sends of one path once led to the wrong conclusion that no sends go out to that audience. The same holds for a definition that says 「이 데이터는 없다」: it records that its author did not find the data at the time.
- Proxy metrics. "Everyone who saw this screen is in group A" does not mean that everyone in group A saw the screen. Use a proxy to compare trends, not to read shares.
- Holidays. Do not take them out of the table or the averages; mark them. If an effect is suspected, give the value with and without them side by side. An item that is unusually low on the first working day after a holiday looks like a surge once that day becomes the D-7 reference. A holiday is still judged: compare it with days of the same kind (earlier holidays, or weekend levels), so that an outage on that day is not passed over as 「연휴」.
- The day a definition changed. Do not compare across it. One boundary moved by a day makes one segment grow structurally and its neighbour shrink by as much; read that neither as a result nor as contamination. Compare the last 7 days with the previous 7 only from the day both windows lie after the change.
- A rename against a real change. If the total is unchanged and one name fell by what another rose, a name changed. If no name disappeared, the existing names are unchanged and the total rose, it is real inflow. If the whole item fell, first see whether one sub-path dropped out.
- A total over items of very different size. A screen with 100 a day is 0.8% of a total of 13,000 and can die entirely without showing. Look item by item.
- Conversion rates whose completion is defined differently per screen. Do not set 93% beside 65% and read "this screen is the problem".
- A ratio that differs a lot by weekday. Read the weekday-matched difference, and write that the basis is thin when each weekday has only 2–3 baseline days.

## Display axis and monitoring axis

- The default axis of the table is one that means something to the reader (user state). Open the entry-screen axis only when you have to dig into why. Per screen the converted users stayed 248 → 248, while summed by user state they went 259 → 275: the share that other screens brought in from users in the same state did not show in the per-screen table.
- The grid that hunts for cut-offs keeps running on the screen axis. Combined, a small screen can die entirely without showing. This table goes into the output only when something is wrong.
- A combined table carries one line on the mix of screens. When conversion differs by 30%p between screens, the combined rate moves with the mix: a 5%p change in the mix moves the rate by more than 1%p.
- When a combined ratio is `밴드 밖`, split it with `scripts/mix_effect.py groups.csv` into composition effect and within-group effect before judging. The columns are `group`, `n_prev`, `k_prev`, `n_cur`, `k_cur` (n the denominator, k the numerator, for the earlier and the later period); the groups do not overlap and add up to the whole. Write the result like 「전환율 -2.0%p 가운데 -1.5%p 는 전환이 낮은 집단의 비중이 늘어서고, 집단 안에서 나빠진 몫은 -0.5%p 다」. That one line decides whether the job is to fix a screen or its wording, or to find out why the inflow changed. A larger within-group effect is the real signal.
- Write scale in four ways. "100 times" means one thing when one person did it 100 times and another when 100 people did it once.

  | Measure | Question it answers |
  |---|---|
  | Events | How much more of the behaviour is there |
  | Unique users | Did more people do it |
  | Converted users | Did the actual result grow |
  | Events per user | Does the same person do it more often |

  Daily user counts added over 7 days are person-days: someone who comes on three days counts as 3. When you report a large change, count again in unique users. One and the same change has read +6.8% in events, +2.3% in person-days and +1.3% in unique users.
- When events per user rose, look at the share of return visits first. It may be people who did not finish coming back. Users who entered on two or more days converted 10–20%p lower than users who entered on one day only.

## Cause of a flagged item

Investigate every flagged item once before the table is finished. Do not toss out a 「가설」 and stop there. Start with the step that applies; not all are needed.

1. Check what is known first. If "Before trusting a value" or the notes on the item list name a candidate, verify it directly from that column or source. Do not stop at "it may be another send": see whether that send really went out that day. If it did, the cause is `확인됨`. If there was none, write `원인 미확인` with 「그 발송 아님(그날 발송 없음)」.
2. List the items that moved together on the same day. If several moved in the same direction, write that they may share a cause, and go no further than `유력`.
3. Split along an axis: device, segment, hour. A concentration in one place is the lead to the cause.
4. If it is still not found, leave it at `원인 미확인` and write 「확인한 것: 발송량 정상, 세그먼트 쏠림 없음, 같이 움직인 항목 없음. 아직 보지 못한 것: ○○」, so the next person does not check the same things again.

Look first inside the results already queried. If that is not enough, send one or two short queries more. Do not open a whole new investigation.

## Output shape

Write in this order from the top.

1. Time of the query and the decision day. Anything the pre-flight checks caught goes above them.
2. Cut-offs and plunges. If there are none, say 「모든 항목이 살아 있다」 in one line. Left out silently, nobody can tell whether it was checked or forgotten.
3. The item table, then the daily values with weekly totals, then the `※` lines.
4. Weekly items, only on their set weekday.
5. 「판정 불가」.
6. 「가설 (확인 필요)」.

Do not close with "this is a problem" or "this is normal"; the reader draws that conclusion. Passing a real anomaly off as an instrumentation fault and repeating a false alarm both really happen, so hand over the material plainly and state a cause only as far as it was verified.

Where the destination renders Markdown tables, use a table. For a destination that cannot, switch to a code block with the columns aligned by spaces. The numbers below only show the shape.

```
결제 진입 브리핑 · 2026-11-09 10:20 조회 · 판정일 2026-11-08 (일)

끊김 1건: coupon_box 가 11-05 부터 4일째 0 이다. 마지막 값은 11-04 의 104명.

| 화면 | 판정일 | 전일 대비 | 같은 요일 중앙값(±밴드) | 규모 판정 | D-7 대비 | 결제 전환(판정일) | 직전 7일 → 최근 7일 | 전환 판정 |
|---|---|---|---|---|---|---|---|---|
| coupon_box | 0 | 0→0 | 103 (±20) | 끊김 | 100 (-100.0%) | - | 84.9% (608/716) → 85.0% (233/274) | 차이 없음(±5.1%p) |
| cart | 8,707 | 8,788→8,707 (-0.9%) | 9,197 (±192) | 밴드 밖 | 8,614 (+1.1%) | 88.0% (7,662/8,707) | 88.0% (68,983/78,389) → 88.0% (66,446/75,507) | 차이 없음(±0.3%p) |
| search | 8,343 | 8,494→8,343 (-1.8%) | 8,468.5 (±184) | 정상 | 8,685 (-3.9%) | 87.5% (7,300/8,343) | 87.5% (67,484/77,126) → 87.5% (66,960/76,527) | 차이 없음(±0.3%p) |
| home_banner | 43 | 51→43 (-15.7%) | 46 (±14) | 정상 | 42 (+2.4%) | 37.2% (16/43) | 42.4% (140/330) → 37.1% (121/326) | 차이 없음(±7.6%p) |

최근 7일 / 주간 합계
- coupon_box: 74 · 96 · 104 · 0 · 0 · 0 · 0 / 합 274 (직전 716 ±63, -61.7%) 밴드 밖
- cart: 11,729 · 11,558 · 11,793 · 11,525 · 11,407 · 8,788 · 8,707 / 합 75,507 (직전 78,389 ±785, -3.7%) 밴드 밖
- search: 12,101 · 11,877 · 12,072 · 11,939 · 11,701 · 8,494 · 8,343 / 합 76,527 (직전 77,126 ±784, -0.8%) 정상
- home_banner: 48 · 48 · 41 · 43 · 52 · 51 · 43 / 합 326 (직전 330 ±51, -1.2%) 정상

※ cart: 10-30 부터 낮다(그날부터 7일 합 75,533, 한 주 전 80,722, -6.4%). `원인 미확인`. 확인한 것: search 는 같은 7일에 +0.4% 로 그대로, 전환율 그대로. 아직 보지 못한 것: 10-30 앞뒤의 배포 기록.
※ home_banner: 전일 대비 -15.7% 지만 하루 40~50건이라 밴드(±14) 안이다.

판정 불가
- 알림 메일 발송량: `조회 실패`. 11-08 의 발송 결과 메시지가 없다. 창을 하루로 넓혀도 없고 마지막 메시지는 11-07 이다.

가설 (확인 필요)
- coupon_box 가 끊긴 것(11-05)과 발송 결과 메시지가 없는 것(11-08)이 한 배치 문제에서 나왔을 수 있다. 날짜가 달라 근거는 약하다.
```

- Scale and conversion sit side by side in one table, not in a table each. Seeing on one row whether conversion moved on the day entries jumped is what keeps a combination like "entries surge, conversion plunges" from being missed. Compute scale first, print side by side. Only an upstream volume such as sends gets a table of its own, with the entry and conversion table under it.
- List the daily values of the last 7 days as numbers and end the line with the weekly total and its verdict. Daily values tell more than one average, and a reader who skipped a day sees the day they missed.
- Flagged rows move to the top of the table, `끊김` and `급감` first. If every scale verdict is `정상`, say so in one line above the table.
- With nothing wrong, the table on the monitoring axis shrinks to one line: 「5개 화면 모두 살아 있음, 29일 격자에 0 인 칸 없음」.
- Investigation results hang under the table, one `※` line per item. Do not add a column: the amount differs per item and breaks the table. Items bound to one cause share one line.
- A combination that is 0 for the whole period is left out of the table. One that had a value recently stays, even at 0.
- On a day with a breakdown table, write at least one line of analysis: which cell stands out most, and whether that comes from the mix or from the rate inside a group. With nothing outside the band, write 「모두 밴드 안」, the single largest difference and its band width.
- 「가설 (확인 필요)」 gathers only what does not fit in one table and spans several.

## Alert ledger

On a day that raised a `끊김`, `급감` or `밴드 밖`, append one line per alert. A day when everything is normal gets no line: a long ledger goes unread. Without the ledger there is no way to tell whether a threshold is right.

```
| 날짜 | 항목 | 수치 | 판정 | 조사 결과 | 사후 분류 |
|---|---|---|---|---|---|
| 2026-09-14 | checkout | 주간 합계 -11.1% | 밴드 밖 | 직전 주의 닷새가 잠깐 높았다. 그 앞 주와 견주면 -5.4% | 가짜 경보(직전 주가 튐) |
| 2026-09-14 | reorder | 판정일 -37.7% | 밴드 밖 | 기준선이 튄 날 하루에 끌려 올라갔다 | 가짜 경보(기준선에 튄 날) |
```

- The later classification (`사후 분류`) is `진짜` (real), `가짜 경보` (false alarm) or `미확인` (unknown). If it cannot be settled that day, leave it empty and fill it in once known, with the reason in parentheses. Reasons that came up often for a false alarm: `기준선에 튄 날` (a spike in the baseline), `직전 주가 튐` (the previous week spiked), `구성 효과` (composition effect), `정의 변경` (definition change), `경로 이동` (a path moved), `명절` (holiday), `낡은 문턱` (stale threshold).
- An incident the briefing should have flagged and did not gets a line too, with `놓침` (missed) as its later classification. A ledger of false alarms alone only ever argues for a wider band.
- The ledger is not read on every run. Skim it once on the day the weekly items run.
- When the same item has collected `가짜 경보` 3 times, or one `놓침`, its criterion is wrong. Propose a threshold change to the user, and write the day and the reason of the change on the item list.

## Weekly items

What is not worth a look every day, yet does not show in the daily items, runs along on a set weekday.

- Stock and net change. The daily items are all flows, so they cannot show whether what has piled up is growing or shrinking. Carry the level, the average daily inflow and outflow, and the net change, and add one line on how many days it takes at the present pace. When the direction of the net change flips, report it at the very top even if every daily item is normal.
- Count the stock from a table that holds the current state. Use change history only to count changes. A count taken from history once left out everyone whose history had stopped before the query window, and came out at one eighth of the real figure.
- Inflow includes people who were already handled and left. Counting only those still there understates it.
- Conversion by exposure number: the first, second or third time the same person is shown the same thing. User counts that start over every day do not show which exposure a person is on, and a 7-day window undercounts it too. Count over about 8 weeks of history. Each later exposure holds only people who did not respond before, so do not conclude that a decline from one exposure to the next is fatigue. People who came in before the history window are counted as on their first exposure, so first-exposure conversion comes out a little low.
- When the share of return visitors rises, the overall conversion rate falls by itself. Before reporting a decline in conversion, see whether the audience still to be reached is shrinking.

## Adding an item

- Put one line on the item list and save the query. Run it once before saving. An unverified query sends wrong values out silently every day from then on.
- Write down first roughly what the number should be, then compare it with what came out. The query above that returned one eighth of the stock ran without an error. Running is not the same as being right.
- A query that could not be verified gets the status `보류` and stays apart in the drafts folder. The briefing does not use it.
- When copying from someone else's definition, read the notes attached to it (what the denominator means, what is mixed in, the baseline window). Shorten the query window, but not shorter than the start of the baseline window. Decide whether to restore an axis the original folded away (screen, segment); scale monitoring needs that axis. After shortening, check that the values overlapping with the original still come out the same.
- A join that ties entry to completion carries the date in its join key. Without the date boundary an entry from two months ago joins today's completion and inflates the conversion rate: 76% came out as 84%, and 44% as 64%.
- A user whose segment changes within a day is fixed to the value of that day's first event. Picking an arbitrary value, or counting per segment, counts the same person twice; conversion has been off by up to 4%p.
