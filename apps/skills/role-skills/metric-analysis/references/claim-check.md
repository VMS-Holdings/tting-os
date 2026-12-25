# Before writing 「n% 늘었다」

That the total reproduces and that the story told with it holds (seasonal demand, growing interest) are two separate things. Recomputing the metric as claimed usually ends at "yes, it rose". Split it by subject, category and date, and the added part often turns out to be a few subjects, a one-day event or one release.

## Eight steps

Do them in order. Do not skip the later steps when an earlier one finds a cause: nothing says there is only one.

| Step | Do | If it catches something |
|---|---|---|
| 1. Reproduce | Recompute the claimed metric with the same definition, period and filters | If it does not reproduce, sort out the difference in definition and stop |
| 2. Daily trend | Spread the monthly or weekly total over days and plot it | A step on one date makes that date the question for every later step |
| 3. Concentration | Split the added part by subject (seller, shop, account) and see what share the top few hold | If one or two hold most of it, it cannot be written as a change in the whole category |
| 4. Subcategory and region | Split by subcategory and by region | Subjects of another category are mixed in, or one region holds it |
| 5. Same time last year | Look for the same subjects and the same shape a year earlier | What repeats every year is not news: it is seasonality, or that subject's operating habit |
| 6. Other categories | See whether other categories rose over the same period | If all rose, the cause sits at the level of the whole service |
| 7. Releases and campaigns | Look for feature releases, experiments, changed exposure slots and changed search links around the step date | Count what went through that path (conversions within minutes of the exposure) and give the path's share of the added part as a number |
| 8. Verdict | Choose one of the three values below | |

- Step 7 starts from the ledger's `세상이 바뀐 날` when there is one at hand. If the date is not there, search release records, the experiment list and announcements by that date and the feature's name.
- A step you could not do for lack of material is reported as not done, and the possibility it leaves open goes under `확인하지 못한 것` in the report.

## Verdict

| Verdict | Condition |
|---|---|
| `써도 됨` (usable) | The added part is spread over many subjects and regions, and no release or campaign explains it |
| `조건부` (usable with its cause) | The increase is real, but its cause is a feature release or a change in exposure |
| `쓰면 안 됨` (not usable) | Most of the added part is one or two subjects or a one-day event. Or the figure does not reproduce |

- `조건부` can be published when the cause is written with it: give that sentence, as the last step of the example does. With `쓰면 안 됨`, give instead the sentence the data does support, or say that none can be printed. An increase produced by exposure is still a signal of demand. Do not retell it as another story such as "seasonal demand".
- A small increase, even a single-digit percentage, is usable if it is real.
- Beside the verdict, judge two things separately: `합계 지표: 맞음` or `틀림` (the total) and `하려는 이야기: 맞음` or `틀림` (the story). The requester usually wants to know about the story.
- What steps 4 to 6 catch decides the story. If one region holds the increase, the same subjects repeat it every year, or other categories rose as well, the story "something new happened in this category" is `틀림`.
- Report in the shape given in SKILL.md, with the verdict line directly under `질문`: `판정: 조건부 / 합계 지표: 맞음 / 하려는 이야기: 틀림`. The findings list only the steps that caught something.

## Usual causes by shape

| Shape of the increase | Usual cause | How to check |
|---|---|---|
| A step up on one date | A feature release (a prompt or a button that invites the action) | Compare with release dates; count separately the conversions that went through that screen |
| A single spike on one date | An event or a batch job by a few subjects | That day's counts per subject, largest first |
| Concentration in one month, every year | A seasonal operating habit of a few subjects | The same subjects at the same time last year |
| Search volume rose | A search-result link placed somewhere such as the first screen | Split search entries by source |
| Every category rose together | A service-wide event or policy change | Other categories over the same period |

## Example

An online bookstore wants its press release to say 「9월 자기계발서 신간 알림 신청이 8월보다 33% 증가, 가을 독서 수요」. The review count it meant to print alongside was checked too.

1. Reproduce: 33% is right.
2. Daily trend: the increase is a step that appeared in one day, August 24.
3. Concentration: the counts that jumped on the step day sit with two publishers.
4. Subcategory and region: the rise in reviews came from five bookshops in one region posting in bulk in September.
5. Same time last year: those five did the same last September. Not news.
6. Other categories: alert sign-ups rose more for self-help books than for other categories.
7. Releases and campaigns: on August 24 a prompt that invites an alert sign-up when a book is saved to the shelf went out to all users. Saves did not change, but sign-ups within three minutes of a save went from 125 a day to 343, about 60% of the added part.
8. Verdict: `조건부`, `합계 지표: 맞음`, `하려는 이야기: 틀림`. Write 「알림 신청을 권하는 창을 넣은 뒤 신청이 늘었고, 자기계발서는 다른 범주보다 더 늘었다」. Do not write "autumn demand".
