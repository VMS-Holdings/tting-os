# Insight post (`발견 소식`)

Find where the funnel leaks most, split the cause, and let the reader choose one thing to do this week. The post succeeds when the reader can make that choice. It has no slot for listing metrics that went up or down: a number that merely moved is not carried, and a finding has to run through where, who, why and what to do about it. Examples use an online bookstore.

## Weekday table

Each weekday goes deep on one topic. Running every 7-day funnel every day produces nearly the same post as yesterday. The weekday is the day the post is sent. Fill the table in with the readers when the post is first set up.

| Sent on | Topic |
|---|---|
| Mon | Do people who put a book in the cart finish paying |
| Tue | Do people who search put a book in the cart |
| Wed | Do new sign-ups settle in (sign-up → first order → reorder in week 2) |
| Thu | Are coupons used, and do they lead to the next order |
| Fri | Wrap-up of the week: a ranking of the actions worth trying and a check on past proposals. The funnel is not queried again |
| Sat, Sun | Sent only when there is an anomaly signal |

- The anomaly check runs first, every day. It gets one line only when something tripped; with nothing, say nothing.
- On Sat and Sun with no anomaly signal, send nothing and finish.
- On Fri, read the posts and replies from Mon to Thu, and rank up to 3 actions by the reactions and replies they drew. Take the funnel numbers from that week's posts and state their base period. This is the one case where a post does not query afresh.
- If the conclusion is the same as in the past posts of that weekday (SKILL.md, "Rules for every post"), cut it to the one line 「지난주와 같아요」 and look at the next largest leak or at another group. If that yields nothing new either, send the short edition.

## Period

- Compare the last 7 days with the 7 days before them. A single day is no basis for a finding: weekday and chance weigh too much.
- The end date is the last day whose wait for conversion is over (SKILL.md, "Rules for every post").
- Even when the schedule's instruction says 「전날 0~24시 기준」, the funnel uses the period above. Only the anomaly check looks at the previous day alone.
- A funnel that takes 14 days to observe (sign-up → reorder in week 2) looks only at cohorts whose 14 days have fully passed. Compare the cohort that signed up 2 weeks before the base period with the cohort of the week before that.
- If the query hits a capacity limit, run it twice, one week each, or shorten the period and say in the post what was shortened. Do not substitute sampling or estimates.

## Read before writing

Read the last 7 days of the chat room where the team works and the most recent weekly meeting document, and note three things. Name any source you could not read at the end of the post.

- Work and experiments under way. Tie the action to them. Do not write up something already being done as a new proposal.
- Deploys, notification sends and campaigns inside the period. They are the first candidates for why a number changed.
- The proposal made last time: whether it was carried out and whether a result is in.

## Where to look

Pick up to 3 candidates in this order. A scheduled run digs into them and carries only the best one.

1. The step that loses the most. Drop-off = starts − completions.
2. Groups in similar conditions with very different conversion. That means there is a standard to copy.
3. A step that changed from last week. First split whether the mix changed or the conversion rate did.

Drop a candidate when only things the team cannot change are left (weekday, season, another team's screen).

- An entry path that loses many and converts below the overall rate is the first place to look. A path with many people who only came to browse converts low too, so do not conclude that the screen is at fault.
- A low share starting in the first week calls for an action that helps people start. A low share doing it again in week 2 although they did it in week 1 calls for an action that brings them back.
- A small gap between coupons used on the day they were received and coupons used within 14 days means they are used only on the spot. A reminder notification is worth an experiment.

## Narrowing the cause

Once a step explains it, do not go on to the next.

1. Is it an aggregation problem? Lost logs, a renamed event, a redesigned screen, a failed query. Suspect this first when one screen or one entry path alone is near 0.
2. Did the mix change? A large composition effect from `scripts/mix_effect.py groups.csv` (columns `group`, `n_prev`, `k_prev`, `n_cur`, `k_cur`; groups that do not overlap and add up to the whole) means each group converts as before and only the shares moved. Fixing a screen will not solve that; find out why the inflow changed.
3. Did the conversion rate change? A large within-group effect means that group really converted less. Line the timing up with deploys, experiments and notification sends of the same period.
4. Was it always low? If it equals last week there was no change; treat it as room for improvement and look at what differs from a group in similar conditions that converts better.

## What qualifies as a finding

- Each group compared has a denominator of 1,000 or more and 100 or more completions. For a funnel that gathers few per week, such as a cohort of new sign-ups, a denominator of 300 or more.
- If it is a change, it still leaves the usual range of wobble when the period is moved 1 and 2 weeks earlier and run again.
- Looking at many groups at once turns up one that spikes by chance. Do not conclude from the single group that stands out most.
- The team has a lever it can pull.
- Counter-evidence was looked for at least once: is it the same in other groups, did the 2 weeks before point the same way, is the sample large enough. A candidate that does not survive is dropped. If one candidate is left, carry one.

## Common misreadings

| Easy to read it as | What is actually there |
|---|---|
| People who act a lot convert a lot | They cared more to begin with. No ground for "more of the action brings more conversion" |
| The side that got reactions keeps using it | It may be the side that was doing well anyway, so both are high. Match the bands of exposure count before comparing, and still write it as `가설` |
| The side with many reactions piled up does it again | Reaction and view counts are totals to date, so some arose after the repeat. Use them only to form a hypothesis |
| People who got an event coupon buy again | Split off those who were using coupons already |
| People who saw the banner act more | Some would have acted without the banner. Compare before and after exposure, or against a group that did not see it |
| People who went through the guide on their own finish more | They may have meant to all along. Do not write the difference up as the guide's effect |
| The most recent stretch is low | The wait for conversion may not be over |

## Action card

Recommend one lever per finding, the one that follows from it. Do not list several. Show the expected size as a formula; the numbers in the example line are for illustration.

```
대상 N × (목표 전환율 − 지금 전환율) = 7일에 +N건
예) 쿠폰함을 연 10,000명 × (55% − 50%) = 7일에 +500명   (숫자는 설명용이다)
```

- Take the target rate from a better group in the same conditions or from a past experiment, and name the source. Do not assume the whole gap closes. With no basis, state the assumption, as in 「격차의 4분의 1을 줄이면」.
- Set the success criterion before starting. For an experiment, one primary metric and one metric that must not get worse.
- Do not use as the denominator a screen-entry record that is written at the moment of exposure. Records stamped before the exposure are missing from it, and the result is skewed.
- Work that needs another team's screen or feature is not assigned as a task. Write it as 「함께 볼 만한 아이디어」.

## Anomaly signal

Look at the previous day alone for a burst of behaviour that is not usually there, such as reviews with the same wording arriving all at once.

- The threshold combines the size itself with a multiple of the maximum of the previous 7 days. Set it by trying it on the past 14 days (SKILL.md, "Rules for every post"). No result is the normal case.
- Leave out from the start the cases where moving all at once is normal, such as a review event run by a publisher.
- Do not conclude that what tripped is manipulation. Write 「확인해 볼 만한 무더기 리뷰」 and attach a link to a screen where it can be checked.

## Output shape

The body stays within 10 lines: headline, one line per finding, one line per action, and the anomaly signal only when something tripped. Evidence goes into replies. The body alone has to tell the reader what to do.

```
[서점 퍼널 소식] 2026-11-01 ~ 2026-11-07 (직전 7일과 비교)

{가장 중요한 발견과 할 일을 한 문장으로. 핵심 숫자 하나를 넣는다}

발견 1. {결론을 문장으로}
- 어디서: {퍼널 단계}에서 {시작 N} 중 {완료 N}, {N}% ({비교 대상} {N}%)
- 누가: {차이가 몰린 집단}
- 왜: {원인} [{확인됨 | 유력 | 가설}]
- 반대 증거: {확인한 것과 결과}

액션 1. {동사로 시작하는 할 일}
- 대상과 방법: {누구에게, 어느 화면이나 수단으로, 무엇을}
- 기대 규모: {계산식과 결과}
- 성공 기준: {지표, 지금 값 → 목표 값, 확인 시점}
- 첫걸음: {이번 주에 할 수 있는 가장 작은 일}

이상 신호: {걸린 것 한 줄. 없으면 이 줄을 뺀다}

퍼널 한눈에
{오늘 조회한 퍼널마다 한 줄. 시작 → 완료 N% (완료 N/시작 N)}

지난 제안: {제안} → {실행 여부와 결과}

덧붙임: {조회하지 못한 것, 해석할 때 주의할 점}
```

The labels are fixed: `발견` finding (`어디서` where, `누가` who, `왜` why with one confidence label, `반대 증거` counter-evidence), `액션` action (`대상과 방법` target and method, `기대 규모` expected size, `성공 기준` success criterion, `첫걸음` first step), `이상 신호` anomaly signal, `퍼널 한눈에` funnels at a glance, `지난 제안` last proposal, `덧붙임` notes.

- A finding and its action share a number.
- Only one body is sent per day. The rest goes into replies.

  | Place | Holds |
  |---|---|
  | Body | Title, headline, one line per finding, one line per action, anomaly signal (only when there is one) |
  | Reply 1 | Details of the findings and actions |
  | Reply 2 | 「퍼널 한눈에」, 「지난 제안」, 「덧붙임」 |

- The headline may be witty, like a newspaper headline. The task and the number have to be read first, and it must not hint at a cause that is not there.
- 「퍼널 한눈에」 holds only the lines queried today. The full set appears on Fri and in a direct request.
- Drop a slot with nothing to say. With no past proposal, drop that line too.
- The short edition is 「이번에는 새로 할 일을 만들 만한 발견이 없어요」 plus the funnel numbers queried today and, when there is one, the 「지난 제안」 line. If the data could not answer part of the day's topic, add one line on why and on what would answer it. Nothing more: a few padded posts in a row and nobody reads the next one.
- If every query failed, send only 「오늘은 데이터를 조회하지 못했어요」 and one line of reason. On Sat and Sun do not send even that.
- In a direct request, show the post as a draft and send it when told 「바로 보내 줘」.
- On a day with an action, and in the Fri wrap-up, end the body by asking readers to leave one reaction for an action worth trying and a different one for an action already under way. The next post reads those reactions when it checks the last proposal.
- Do not mention people or groups unless the user asked for it.
- Carry no identifier that could single out a person. Name an exemplar only when showing a case to copy.
