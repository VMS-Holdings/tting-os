# Write a results report or a document for sharing

The reader is a colleague who does not know this work. Start from one question: after reading, what does this reader have to decide or do differently? The answer fixes the order of the text and what stays in it.

## Settle before writing

What the user fixed (reader, tone, format, level of detail, what has to stay) comes first. Do not ask for what the request already tells.

| Input | What it is | When the request does not tell |
|---|---|---|
| Material | The original: analysis memo, experiment result, meeting record, incident record | If you could not read it to the end, say how far you read |
| Reader | Another function that knows the same product, or people who do not know the product | Write for 「같은 제품을 아는 다른 직군이 각자 읽는 글」 (another function that knows the product, each person reading alone) and say that you did |
| Format | A text each person reads alone, or slides presented aloud | The same default |

For readers who do not know the product, explain what the feature does first and at more length, and leave no team term in the text.

When the request names readers who decide different things, write a text for each. The numbers are the same in all of them; what comes first, how much is explained and what is asked follow each reader's decision.

## Steps

1. Write the reader's decision in one sentence, like 「운영팀이 재입고 알림을 모든 도서로 넓힐지 정한다」. 「상황 공유」 (sharing the situation) is not a decision: it leaves the reader nothing to do.
2. Write the three lines of the next section. If one of them cannot be written, do not start the body. Read more of the source or ask the user.
3. Pick the flow from what the reader wants to know. Open `references/document-kinds.md` when the text is not a results report or when a document you were given is being turned into a shared one.
4. For each piece of the source decide: cut, reword, or fold into the appendix.
5. Write. Whether a number becomes a sentence, a table or a chart is decided by `references/chart-choice.md`.
6. Run the checks, then hand over with what was cut and what needs confirming.

## Three lines before the body

They are working notes: the title, the headline numbers and the `다음` slot are built from them.

1. The result in one sentence: a complete sentence with a number in it. 「재입고 알림을 받은 사람 가운데 하루 안에 다시 주문한 사람이 31%에서 44%로 늘었어요.」
2. At most three headline numbers, each with its period and its population (the denominator).
3. The next step or the ask: what happens next that the reader should know, or what you want the reader to do.

- No result, or a bad one: write it as it is. The result sentence then says what was learned and what was decided: 「해지 화면의 할인 제안은 해지를 줄이지 못했어요. 제안을 본 사람이 10명 중 1명뿐이어서, 다음에는 보여 주는 위치부터 바꿔요.」
- No next step in the source: do not make one up. Write 「아직 보지 않은 것」 (not looked at yet) from the limits and unverified items the source names, and ask the user for the real plan.

## Pick the flow

| What the reader wants to know | Flow of the text | Hold to |
|---|---|---|
| What changed, and by how much | The slots of a results report, below | Do not reorder the slots |
| Why it came out this way | The trouble people really have and its size → the comparison that narrowed the cause → what to do now, with the cost and risk of each alternative → what could not be confirmed | Keep what was observed apart from the effect you expect |
| How a product or policy changes | The present problem and its evidence → who it applies to and who is excluded → from when who can do what → exceptions and recovery → launch and success criteria | Do not write a proposal as if it had shipped |
| How it works and where it stops | Input and actor → normal behavior and result → failure conditions and the response to each | Follow both the request and the response |
| What was decided and who takes over | Decision and reason → what was put on hold → owner and due date | Keep agreed, proposed and on hold apart |

If no row fits, use this order: the conclusion, where what really happened, why it happened, what to be careful about when reading it, what comes next. The order in which you investigated is not the order the reader wants.

- A premise that changes the interpretation is stated before the final proposal, or where that phenomenon is discussed. A long list of aggregation definitions after the proposal blurs the ending.
- Start a new chapter where the reader's question changes, not where the source's heading numbers or tables do.

## Slots of a results report

| Slot | Content | Size |
|---|---|---|
| 1. `제목` (title) | The result sentence | 1 sentence |
| 2. `큰 숫자` (headline numbers) | The headline numbers with their conditions | 2 or 3 |
| 3. `무엇을 했나` (what was done) | An explanation for someone who does not know the feature. A screenshot if there is one | 2 to 4 sentences |
| 4. `결과` (result) | Before and after: one bar chart or one small table | A table of 6 rows or fewer |
| 5. `그래서 무엇이 달라지나` (what changes because of it) | What changed for customers, for the people who operate it, for the team | 2 or 3 sentences |
| 6. `다음` (next) | Next step, ask, what to decide together | 1 to 3 items |
| 7. `읽을 때 주의할 점` (read with care) | Only the limits that could change the conclusion | At most 3 lines |
| 8. `함께한 사람` (people) | Only when the source names them | 1 line |
| 9. `부록` (appendix, folded) | How it was measured, long tables, the link to the detailed document | No limit |

- Delete a slot that has no content. A text read alone finishes slots 1 to 8 within three screens. The body holds at most two tables and figures together; the rest become one sentence or go to the appendix.
- In a report from an experiment, operations or an analysis, the reader also looks for the target next to the actual value, where the result differed from what was expected, and which other explanation is still open. They go into `결과` and `읽을 때 주의할 점`. Leave out a target or an expectation the source does not hold.
- Slides carry one message each, 10 to 15 slides, in this order: cover (the result sentence), three things to talk about today, what was done, headline numbers (one number per slide), before and after, what changes because of it, next, read with care, last slide (the cover sentence again).
- `읽을 때 주의할 점` reads like this: 「적용 뒤 8일만 본 결과예요. 기간이 짧아 수치는 달라질 수 있어요.」 「알림이 없었어도 주문했을 사람이 섞여 있어요.」 「한 달 뒤에도 다시 주문하는지는 아직 보지 않았어요.」

## Cut, reword, fold

Each piece of the source gets one of three treatments. When in doubt, cut.

| Treatment | Applies to |
|---|---|
| Cut | Experiment keys and config keys, table and event names, change-request and ticket numbers, code, SQL, the work process and its trial and error, variant names used only inside the team, a table that says the same as the conclusion |
| Reword in plain words | Statistical terms, metric abbreviations, team terms, English feature names |
| Fold into the appendix | How it was measured and the comparison baseline, the full tables per day and per group, the link to the detailed source document, data sources |

- A limit that could change the conclusion is not cut. It goes into `읽을 때 주의할 점` in plain words.
- Key content is never folded. What is folded is the appendix, and the lookup values and large tables named under "What is read and what is recomputed". When a detailed source document exists, the appendix holds one line with its link and does not copy its content.
- Whether a name is dropped or explained depends on the reader. A colleague who has to find code or a metric by that name gets the meaning first and then the name: 「새 버전을 일부 사용자에게만 먼저 여는 방식(단계 배포)」. A reader who will never use the name gets only what the thing does.

Rewording in plain words changes the meaning most easily here:

- 「유의하지 않음」 is 「차이가 있다고 말하기 어려워요」 or 「건수가 적어 확정할 수준은 아니에요」, never 「차이가 없어요」. A difference that was not confirmed, no difference at all, and a value that was not recorded are three different facts.
- A confidence interval is said as the range the real difference may lie in: 「실제 차이는 ~쪽부터 ~쪽 사이일 수 있어요」. When that range still holds a difference that would matter, the body says so, and the result reads 「아직 가려내지 못했어요」, not 「효과가 없었어요」.
- Control group and treatment group are 「기능을 안 본 사람」 and 「본 사람」.
- A ratio is not given by its name alone. Say whose ratio it is and what they did: 「노출 비율 41.3%」 is 「대상자 10명 중 4명에게 보였어요」.
- A verification step, such as whether the two groups were split evenly, leaves the body. The appendix keeps one line: 「비교한 두 집단은 고르게 나뉘었어요」.

## Numbers in a report

- A value comes from the source. The difference of two values (`%p`, a multiple, a count difference) may be computed; any other calculation shows its formula in the appendix. A missing value is asked for, not made up.
- The source can disagree with itself. Before a table of the source goes in, check it against the other figures that count the same thing: daily rows against the period total, a count against its ratio and population. When they disagree, the table does not go in, and the disagreement comes first among the numbers to confirm.
- Every number carries its period, population and unit: 「44% (3월 4일~11일, 알림을 받은 1,280명)」.
- Before and after is written `31.2% → 44.0% (+12.8%p)`. A difference of two ratios is in `%p`, a multiple is 「3배」.
- Use only the digits the reader needs: 「44%」 as a headline number, 「44.0%」 in a table. One screen holds at most three headline numbers.
- A ratio comes with a count that shows the size: 「하루에 약 20건이 더 주문돼요」. An adjective such as 「대폭」 or 「크게」 is replaced by the number.
- Do not line up five or six numbers with commas in one paragraph. The body keeps the one comparison that shows size and direction; values per day and per item go to a table or a chart.
- When two numbers with different bases appear together, the body explains why they differ.
- Compare over the same period, unit and denominator. If conversions went up, look at whether exposures went up too. One reproduction does not support an estimate of the overall frequency or of the improvement.

## Titles and sentences

- The title is the result sentence. 「재입고 알림 효과 분석」 becomes 「재입고 알림을 받은 사람 중 하루 안에 다시 주문한 사람이 31%에서 44%로 늘었어요」.
- Subheadings are sentences too. A confirmed result names the population and the difference. A matter not decided yet is written as the question to decide: 「품절이 잦은 책에도 알림을 보낼까?」
- A heading that would still make sense when moved into any other text, such as 「배경」, 「원인」, 「한계」, is rewritten. A heading does not assert a cause that was not confirmed.
- The subject is a person. 「재주문율이 상승」 becomes 「다시 주문한 사람이 늘었어요」.
- The predicate shows what kind of sentence it is: an observed fact 「줄었어요」, the present behavior 「보여 줘요」, a proposal 「~하는 방안을 제안해요」, a matter to decide 「~할지는 결정이 필요해요」, something unknown 「지금 기록만으로는 구분할 수 없어요」. A row like 「버튼을 점검해요. 대기 시간을 확인해요.」 does not tell whether it is work in progress or a proposal.
- Slide titles may end in 「~습니다」.

## What is read and what is recomputed

| What the reader does with it | Where it goes |
|---|---|
| Understands why the conclusion holds and judges it | Body paragraphs that connect the phenomenon, the reason and how far the interpretation reaches |
| Compares conditions or alternatives by effect and cost | A small table or chart next to the body text |
| Looks up or copies one value now and then | A folded block with a clear name, close to that content |
| Recomputes or reanalyzes the figures later | The raw-data table in the appendix |

- An appendix table keeps its rows and columns and is not turned into sentences. Numerator and denominator sit in the same row. Date, unit and aggregation basis are repeated in every table, so that one table alone is enough to recompute. The row of a day whose value is missing stays. A value that was not observed is a blank with the reason; a real zero is 0.
- A weekly ratio is the sum of the numerators over the sum of the denominators. Daily unique visitors are not added up into weekly unique visitors. Compare the totals before and after rounding. Do not estimate a denominator or a precision you were not given.
- In a long document with several chapters, a chapter opens one or two data items. A table of 6 or more columns or 11 or more rows that sits with text is folded.

## Checks

1. The title alone tells what changed and by how much.
2. The subheadings read in a row make a story. Where the order of the investigation is left, move it into the order of the reader's questions.
3. Go back from the conclusion to the observation it rests on. Where the evidence is missing, the statement becomes an estimate or an item to confirm.
4. Read only the finished text and answer what the reader will do and when. Fix every place where the source has to be reopened to answer.
5. Read with the appendix closed. The size and direction of the conclusion and the exception that changes the decision are visible in the body.
6. Compare the numbers with the source one by one.
7. Three or more one-sentence paragraphs in a row: fill in what the reader has to infer between the sentences. A list of 6 or more items, or one item over 90 characters: consider a paragraph or a table. A list that has a reason to be ticked off item by item, such as a checklist, stays. A count announced in the text matches the number of items.
8. Neither body nor appendix holds personal data, secrets, raw logs or sensitive figures that are not public yet. Every recipient reads the appendix too.

## Hand over

- Say in three lines or fewer what was cut from the source and what went to the appendix. Add the numbers that need confirming and what the user still has to put in, such as a screenshot or a link.
- If a messenger post goes with the document, write it in the shape below, within ten lines. The measuring method stays behind the link. When there is no link yet, leave `<링크>`.

```
<기능이나 일의 이름> 결과 공유

<무엇을 했는지 한 문장>

결론: <결과 한 문장>
- <숫자 1: 무엇이 얼마에서 얼마로 (차이)>
- <숫자 2>
- <숫자 3>

<읽을 때 주의할 점 1줄>
<다음 일 또는 부탁 1줄>

자세히 보기: <링크>
```
