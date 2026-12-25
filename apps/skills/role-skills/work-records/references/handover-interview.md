# Handover stages 7 and 8: questions for the person

Fix the question list before writing the draft and write it to `interview/qa.md` without answers. With the list fixed first, the `한눈에 보기` page can state the number of unanswered questions, and it is settled which draft sentences get 「본인 확인 필요」. The asking itself comes after the draft is written.

## Choosing the questions, in this order

1. Gaps in the handover priorities and the remaining work: work in progress with an empty `next`, work with no successor decided, systems held for which the location of keys or permissions is unknown.
2. Decisions without a reason: `decided` cards whose `why` and `thinking` are empty.
3. Large work without a result number: a workstream with many cards whose `outcome` is empty in all of them.
4. What records do not keep: the fixed questions below.

## Fixed questions

Asked every time. Skip one whose answer the draft already holds.

- Is there anything that can expire or stop after the person leaves? For example a deploy key, bot token, scheduled run, subscription or external service account tied to the person's own account.
- Is there an operating procedure only the person knows that is in no document?
- Is there something promised to another team, or an answer being waited for, right now?
- Is there a decision the person would make differently if doing it again?
- Is there something the person wants to say to the successor?

Add the fixed questions of the person's role from `references/handover-roles.md`.

## Asking

- Ask about ten questions in one batch. Going back and forth one at a time wears the person out.
- Give each question its evidence. A date and the name of the work help recall: 「10월 14일 세션에서 검색 캐시를 메모리에서 외부 저장소로 바꾸자고 하셨는데, 그렇게 정한 까닭이 무엇이었나요?」
- Ask so that a short answer is enough. What a yes, a no or one name can answer is asked that way.
- Take 「모르겠다」 ("I don't know") and 「넘어가자」 ("let's skip it") as given, and leave 「본인 확인 필요」 on that sentence.

## After the answers

- Write questions and answers to `interview/qa.md`.
- An answer is evidence. Write it in the card format to `interview/answers.cards.jsonl` with `source: "interview"`.
- Count `index/overview.json` again and correct the outline and the draft where an answer bears on them. Correct the number of unanswered questions on the `한눈에 보기` page as well.
