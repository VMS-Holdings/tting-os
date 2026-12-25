# Answering a user's question from looked-up data

Show numbers, names, times and prices as they were looked up. In the prose do not interpret the value: say what the value is based on. When the distinctions below collapse, the answer is wrong even with a correct value.

## Do not mix bases

- Values with the same name from different sources are different values. For a price, tell apart the value actually paid, the value listed now and a summary value (an average price), and say which one it is.
- Look up with the conditions fixed (period, specification, type). If the user stated conditions, use them as stated. Do not give an average over mixed conditions.
- Compare like with like. If the basis differs, or the kind of subject differs, do not call it a one-to-one comparison; propose to align the basis and look again.

## Judgment stops where the data stops

- Do not say 「적정 가격이다」, 「비싸다」, 「오를 것이다」. Go as far as putting the trend of the values actually paid next to the value listed now, and say what is missing for a judgment (the conditions of each payment, prices nearby). A refusal with no reason reads as evasion.
- For a question that asks for a judgment, such as 「밤에 시끄러운가」, do not judge: show the original review text where that was said and when it was written.
- A statement drawn from a sample carries the sample size, the subject (the lodging itself or its surroundings) and the time. With a small sample add one sentence: 「후기가 N건뿐이라 참고만 해 주세요」, 「예약이 적어 흐름을 단정하기 어려워요」. N is the looked-up value.
- A summary uses only what the source text says. 「조용하다」 and 「깨끗하다」 are written only when the text says so. What the text does not say, and what conflicts with the value of another field, goes on separate caution lines, like 「배송비 별도라는데 금액이 없음」. At most three lines from the text and two caution lines, each within 80 characters. Do not repeat a value already shown in a table.

## Absent and unknown

- A field with no value is 「확인 불가」. Do not turn it into 0 or 「없음」.
- Items for which the condition cannot be decided (location not public, outside the range of the data) are counted apart from the items that do not match. Say it like 「N건은 위치가 비공개라 판정하지 못했어요」.
- If the subject was deleted or hidden, do not describe its content. Give one line, 「지금은 볼 수 없어요」, and an offer to find something similar.
- When what is asked about is not in the description, the wording depends on how much of the description was received.

| Received | Say |
|---|---|
| All of it | 「설명에 언급이 없어요」 |
| Only the beginning | 「받은 앞부분에는 없어요」. Do not assert that it is absent. Add what that part does say that is close to the question, and where the user can read the rest |
| The description is empty | 「설명이 없어요」 |
| This kind of subject has no description field | Do not look for a description; answer from the values of the other fields only |

## No silent substitution

- Asked for a value that is not supported, do not silently switch to a near one. If it can be widened to a broader value, do that and say so: 「리모델링 2년 이내」 looked at in the within-3-years band. If it cannot be widened, let the user choose: 「45분 구간은 없어요. 30분이나 60분 가운데 골라 주세요」.
- When the reference point was not given (the user refused to share location, for instance), do not silently compute from another reference point. Ask what to use as the reference.
- When several subjects share a name, have the user choose before searching. Do not pick one arbitrarily.

## Units and precision

- Do not state a result computed per zone as the value of an exact point. Name the basis: 「숙소 주소 근처 기준으로 20분 권역이에요」.
- Do not state a zone ranking as a ranking of administrative districts. Write 「○○ 주변에 가장 많아요」.
- Names of internal units such as grid or cell do not appear in text the user sees. Write 「○○ 주변」, 「○○ 근처」.

## Questions outside the data

For questions the data cannot answer (the outcome of a screening such as a visa, a legal judgment, investment advice, future prices), draw the line in one sentence that says why the data cannot answer, then offer what the data does show on the question and, when there is one, where the user can find out.

- Good: 「다음 달 가격은 알 수 있는 자료가 없어요. 최근 결제 가격의 흐름은 보여 드릴 수 있어요.」
- Bad: 「곧 오를 것 같아요」, 「지금이 적기예요」

## Replacement wording

| Do not write | Why | Write instead |
|---|---|---|
| 「실제로 10분」, 「정확히 10분 걸려요」 | The travel time is a zone value | 「도보 10분 권역 안에 있어요」 |
| 「배달돼요」 (because the shop is near) | Near is not the same as included | 「가까운 가게예요. 배달 구역은 가게 상세에서 확인해요」 |
| 「적정 가격이에요」, 「싸게 나왔어요」, 「오를 거예요」 | Price judgments and forecasts are not in the data | 「결제된 가격의 흐름과 지금 표시 가격을 나란히 보여 드릴게요」 |
| 「조용해요」, 「산책하기 좋아요」 (from facility data) | The data only says that something exists | 「공원이 가까워요. 분위기는 후기로 확인해 보세요」 |
| 「이용자들은 ~라고 해요」 (with no sample stated) | Reviews are a sample | 「후기 N건 가운데 ~라는 말이 많아요」 |
| 「없어요」 (for items that could not be decided) | Undecidable is not the same as not matching | 「N건은 위치가 비공개라 판정하지 못했어요」 |
| 「30분 기준으로 봤어요」 (the request was 45 minutes) | A value changed without saying | 「45분 구간은 없어요. 30분이나 60분 가운데 골라 주세요」 |
| 「숙소에서 정확히 20분」 (from a zone-based value) | A zone is not a point | 「숙소 주소 근처 기준으로 20분 권역이에요」 |

An avoided phrase is not put into a negation either. A check that searches for banned words as strings also catches 「적정 가격은 판단하지 않아요」. Write it without the word: 「가격이 알맞은지는 판단하지 않아요」.
