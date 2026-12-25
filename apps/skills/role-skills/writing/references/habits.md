# Five habits: what they look like, how to fix them, what to leave

Read this before editing a text. Expressions are endless; the habits behind them are five. Do not catch an annoying expression with a word list. When an expression you have not seen bothers you, decide first which habit it is. If it is none of the five, do not ban the word: give the habit a name and put it in the report.

Put the question of its habit to a marked sentence before fixing it. For compression, metaphor and structure, fix it only when the answer is yes. For a verdict the answer picks the remedy, for report-speak it picks the sentences. "Once is enough" means a single occurrence is fixed. "When repeated" means one per paragraph may stay.

## 1. Compression (`압축`)

Predicates are left out and the text reads like a memo. The effort the writer saved is paid by the reader, who has to reassemble the sentence.

Question: does the reader have to unpack the sentence?

| Looks like | Fix | When |
|---|---|---|
| A dash (`줄표`) joins clauses or inserts an aside. The Hangul vowel `ㅡ` used as a dash is the same | Split into sentences with a period, or use a comma, a colon (between a title and its explanation) or parentheses | Once is enough |
| An arrow (`화살표`) stands for cause or order | Unpack it: 「A 가 B 를 일으킨다」, 「A 다음에 B 를 한다」 | Once is enough |
| An equals sign, as in `원인=센서 오작동` | Unpack it: 「원인은 ~이다」 | Once is enough |
| A sentence that ends in a noun: 「~하는 구조」, 「~가 관건」 | Add the predicate | When repeated |
| A line that ends in 「~임」, 「~됨」, 「~할 것」, 「~필요」 | Write a sentence. Table cells and headings stay | When repeated |
| Words joined by a middle dot (`·`) stand in for a sentence, without a predicate | Unpack into a sentence. A plain list of nouns of one kind stays | When repeated |
| A causal chain packed into one word that only this team knows | Unpack it step by step: what causes what | When the reader does not know the word |

- Before: `3번 창고 재고 불일치 — 정상 범위. 원인=야간 입고 지연→중복 집계.`
- After: 「3번 창고의 재고 불일치는 정상 범위다. 야간 입고가 늦어지면서 같은 상자를 두 번 세어 생겼다.」
- Before: `확인 없이 삭제 금지ㅡ다른 화면이 쓰고 있을 수 있음.`
- After: 「다른 화면이 쓰고 있을 수 있으니 확인하지 않고 지우지 않는다.」

Leave: dashes and arrows inside quoted material (a commit title, a log, someone else's text) are data. So are the ones in code blocks and code spans, in flowcharts, in table cells, and the arrow between a before and an after number (`31% → 44%`).

## 2. Renaming by metaphor (`은유로 바꿔 부르기`)

A thing is called not by its name but by a noun that fits anywhere. Every time the word appears, the reader has to work out what it points to.

Question: can the word be replaced by the real name of the thing?

- Frequent ones: `자리`, `칸`, `갈래`, `축`, `결`, `층`, `뼈대`, `기둥`, `덩어리`. Verbs that inflate a plain action belong to the same habit: `걷어 내다`, `닫다`, `짚다`, `녹여 내다`.
- Do not delete the word. Write literally what the metaphor carried, at the same strength.
- Look for the name of the thing inside the original. If the original has no name for it, do not make one up: write only the meaning that is left without the metaphor, or leave the sentence and point at the word in the report so that the author fills it in.
- A word that names a real thing or action is not fixed: 「표의 칸」 (the cell of a table), 「차트의 축」 (the axis of a chart), 「소수점 자리」 (a decimal place), 「창을 닫는 일」 (closing a window).

- Before: 「주문 흐름에서 한 칸이 빠졌다.」
- After: 「주문 흐름에서 배송지 확인 단계가 빠졌다.」 (the step is named in the paragraph before)
- Before: 「할인 검증은 진입 자리에 둔다.」
- After: 「할인 검증은 진입 시점에 둔다.」 (the original names no screen, so no name was added)

The opposite habit is calling an established term by another Korean word. Readers know the thing by its original name and have to translate back.

Question: what do people in this field really call it?

- Before: 「요청마다 표에 한 줄씩 남고 응답의 판도 함께 적는다.」
- After: 「요청마다 테이블에 로우 하나씩 남고 응답의 버전도 함께 적는다.」

Everyday uses such as 「한 줄 요약」 or 「표로 정리」 are not this habit. A name, once chosen, stays the same for as long as it points to the same thing. A different name at each fix reads as different things.

## 3. Verdict without evidence (`근거 없는 총평`)

A grade is given and the grounds are left out. The reader reads again to find them.

Question: are the grounds for the judgment in the same paragraph?

- Opening verdicts (「핵심은」, 「결론부터 말하면」, 「중요한 것은」): take out the judging words and start with the grounds.
- Grade words (「가장 빠르다」, 「유일하다」, 「사실상 표준」): take out the grade word and keep the grounds. If there are none and the sentence is left empty, take the sentence out and list it under `뺀 문장` in the report, so that the author can bring it back. Whether it is deleted is the author's decision. When the user said the content may not change, the sentence stays: fix its form only, and suggest under `확인할 것` that it be taken out.
- Sentences that only pass on a feeling (「안정적으로 동작한다」, 「크게 개선됐다」): if the sentence would still make sense when moved into any other text, it says nothing about the subject of this one. If the original has a figure or a reason, put that in its place. If not, treat it like a grade word.
- Words that report the work process (「확인 결과」, 「살펴보니」): write the result only. A first person that states a position, such as 「저희 팀은」, stays.
- Words that run down someone else's text or code (「잘못된 방식」, 「나쁜 설계」): replace them with the reason and the alternative. If the original gives no reason, do not make one up; list it under `확인할 것`.

- Before: 「결론부터 말하면 연간 요금제가 가장 완성도 높습니다.」
- After: 「연간 요금제는 가족 공유, 일시 정지, 환불 보장을 모두 갖췄습니다.」 (the three are named in the same paragraph)
- Before: 「이 방식은 좋지 않아서 고쳤어요.」
- After: 「화면마다 같은 분기를 되풀이하고 있어서 한 곳으로 모았어요.」 (the reason is in the original or in the change itself)

## 4. Too much structure (`구조 과잉`)

Headings, bullets and bold stand in for paragraphs. A continuous argument cut into bullets loses its connectives, and the reader has to restore them.

Question: would it read more easily as a paragraph?

- Bullets are for three or more items of one kind, and each item is a complete sentence. A paragraph that was moved into one bullet goes back to being a paragraph.
- A list that repeats a bold label after its colon (`**성능:** 성능이 좋아졌다`) becomes sentences. A label that ends in a period and is followed by new information stays.
- Look at triplets when they repeat. The third item may have been made up to complete the set.
- A table needs two or more criteria to compare by. A one-column table is a list.
- A list of items of one kind, a procedure and a comparison table read better as structure. They stay.

- Before: `**결론:** 도입 보류. **이유:** 예산 초과. **대안:** 기능 둘만 먼저.`
- After: 「도입을 보류한다. 비용이 예산을 넘는다. 대신 기능 둘만 먼저 넣는다.」

## 5. Report-speak (`보고체`)

It is what stays after all symbols and words are gone. Sentences are short and even; the text announces its own structure (「두 가지다」, 「다음과 같다」); definitions are lined up; every paragraph closes with a summary sentence. Each sentence is grammatical, and together they read like a status report.

Question: had a person said this aloud, which sentence would have come out differently?

- Do not fix sentence by sentence. Say the marked paragraph again as a whole: delete the announcement and start with the first item, and join two or three short sentences that belong together into clauses, in the relation they had in the original.
- A closing summary goes only when it repeats the sentences before it. If it holds a new judgment, treat it as a verdict.
- Moving a whole text into a human voice is outside this task.
- In texts with a fixed form (PR body, issue, commit) and in short answers that only pass on facts, note it in the report and do not fix it.

- Before: 「개편으로 달라진 점은 다음과 같습니다. 예약 단계가 줄었습니다. 5개에서 3개가 됐습니다. 결제 오류 문의도 줄었습니다.」
- After: 「개편으로 예약 단계가 5개에서 3개로 줄었고 결제 오류 문의도 줄었습니다.」

## Density thresholds

An expression that people write too is not judged by one occurrence. One that misleads where it stands is fixed from the first: a wrap-up connective in front of a sentence that does not follow from what came before tells the reader of a relation that is not there. The counts below are rules of thumb for when to act, and the script prints a candidate for these signals from the same counts. The script does not count a repeated sentence pattern; read and count that yourself. When you act, do not remove all of them: leave as many as the last column says.

| Signal | Act from | Leave |
|---|---|---|
| `~에 대한`, `~를 통해` | 3 or more in one paragraph | One or two |
| Wrap-up connectives (`결론적으로`, `따라서`, `요약하면`) | 3 or more in one text | One or two |
| Sentence-opening connectives (`또한`, `게다가`, `아울러`) | Two or more sentences in a row | One |
| The parallel 「A 가 아니라 B」 | 2 or more in one text | One. A correction of fact, as in 「원인은 재고가 아니라 배차였다」, stays |
| The same sentence pattern in a row | 3 or more | Two |
| Closing formulas (`~할 때다`, `~인 셈이다`) | 2 or more in one text | One |
| Ending on a guess (`~로 보인다`) | 3 or more in one paragraph | Those with grounds. Change the form only; do not turn a guess into an assertion |
| Ending on a recommendation (`~해야 한다`, `~할 필요가 있다`) | 5 or more in one text | Every one that is a real requirement |
| The same phrase repeated | Look at it from 3 in one text | No fixed number. If a row above applies, follow that row; otherwise use the two conditions for fixing |

When endings on a recommendation are reduced, only those attached by habit become a sentence that names who has to act, or a conditional. The count of obligation words changes and shows up in the script's contrast block, so list it under `의도한 변경`.

Removing the following as AI signals damages a text. Unless they are crowded, they stay:

- numbered lists and subheadings as such
- correct spelling and spacing
- Sino-Korean words in general (`확인`, `검토`, `반영`)
- one or two connectives
- expressions such as `~에 대해` or `~를 통해` where the alternative is longer
