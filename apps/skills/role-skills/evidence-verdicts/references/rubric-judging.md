# Judging a rubric from answers

A rubric (item number, what is asked, the regulation behind it) is used as received. The reviewer asks and records. Each item then gets one of five verdict values, decided by the kind of evidence received for that item.

Order: classify what was received for each item, give one of the five values, count the items that could not be confirmed apart as `미확인`, then write the result table with the version of the judging rules. When the work is split into stages, do only the stage you were given.

## Kinds of evidence

Decide which row each item's material falls into before judging.

| Received | How it is used |
|---|---|
| A concrete statement: what is done now and how, with method, target and period | Evidence for the verdict |
| A concrete statement plus a link you could not open | Judge on the statement. Do not write as if you had read the link; keep the address exactly as received so that the person who checks can go there |
| Only a link you could not open | Not an answer: an address is not the content. If you can still ask, say that you cannot open the link and ask for the relevant part in a line or two. If nothing comes, `미확인` |
| A bare "yes, we do" with no detail | Ask how. If the interview ended before you could, `미확인` |
| A plan or an intention | Not in force. Judge on what is done now, and put the plan and its date in the reasoning. A plan to start something means it is not done now: `미충족`, or `부분` if part of it is done |
| Hedged wording: 「~인 것으로 보인다」, 「~일 가능성이 있다」, 「코드상으로는 ~」 | Not evidence. Common in answers that another agent researched. `미확인` until a flat statement arrives or a person confirms |
| A fact the answerer cannot know: contract terms stated by an agent that only read code, the retention period actually kept, who holds a permission, whether a documented procedure exists | Not settled until a person confirms, even when stated flatly. Code that does something is not the operation doing it |
| Vague statements, or statements that conflict | If the later one corrects the earlier one, follow the later one. If you cannot decide which reading holds, do not fit it to one side: `미확인`, with what must be confirmed |
| The reviewer's own question, or a statement about something else | Not an answer. Do not infer the answer from it |
| Nothing: not asked, or no answer came | `미확인` |

## Verdict values

| Value | Give it when |
|---|---|
| `충족` (met) | A concrete statement says that what the item requires is being done now |
| `미충족` (not met) | The statement clearly says it is not done, or is violated |
| `부분` (partial) | Only part of the requirement is done now. A plan for the rest does not count |
| `해당 없음` (not applicable) | The respondent said the item does not apply to the subject, and the reason fits the nature of the subject |
| `미확인` (not confirmed) | There is no evidence to judge on |

- Judge each item separately, and only on what that item asks. Do not lower it by adding a requirement the item does not have.
- `미확인` is never written as `미충족`: nothing was claimed either way. Its reasoning starts with one of three phrases:
  - 「다루지 못함」: not asked, or no answer came.
  - 「확인 필요」: there is an answer, but it cannot serve as evidence. Continue with what must be confirmed.
  - 「담당 확인 필요」: the item is marked as outside the respondent's responsibility. Do not give `충족` or `미충족` on the respondent's answer; continue with who must confirm, and the answer to refer to.
- If the evidence is valid, give `충족`. When the ground the respondent cites (a regulation, a notice given at sign-up) is found in the reference document and matches, do not lower the verdict because more confirmation would be nice.
- An answer of "we do not do that" becomes `미충족` only after checking that the requirement applies to this subject: the condition written in the item, and the reference document when the rubric cites one.
- Do not quote the reference document (a law, a regulation) from memory: look it up and read it. Wrong article numbers come from memory, and in a review a wrong citation is worse than none. If you could not find it, write that the ground was not confirmed. Do not make up article numbers, system names or procedures to fill a gap.
- If you can still ask, ask. A `미확인` caused by forgetting to ask is one the reviewer could have avoided.

## Result table

Write the result as a Markdown table with these four columns. Two example rows:

```
| 번호 | 판정 | 확인된 사실 | 판정 근거 |
|---|---|---|---|
| 3 | `충족` | 관리자 계정은 팀장 두 명에게만 주고 퇴사자 계정은 퇴사일에 지움. | 권한을 가진 사람과 회수 시점이 답에 나온다. 항목이 요구하는 권한 최소화와 즉시 회수에 맞는다. |
| 4 | `미확인` | 답변 없음 | 다루지 못함. 응답자가 마무리를 청해 백업을 묻지 못했다. |
```

- Every item of the rubric appears, with its own number, in order, with no gap and no duplicate.
- `확인된 사실` (confirmed facts) is written as an audit record: what is being done, in one or two sentences ending in 「~함」 or 「~하고 있음」. Writing the act of saying, 「~라고 답변함」, is not a record of fact. With no relevant answer it is 「답변 없음」. A link that was received goes at the end as `(증빙: <주소>)`.
- `판정 근거` (reasoning) is two or three sentences. The first gives the evidence found, or the fact that there is none. The second says how it compares with what the item requires. A third, if needed, says what to fix, or names what would settle the item (the record, or the part of a document, to ask for) instead of only saying it needs confirming.
- Under the table write the count per value, the numbers of the `미확인` items, and the version of the judging rules as `<규칙 이름>/<고친 날짜>`. Raise the date every time the rubric or the judging guide is changed, so that a stored verdict can be traced to the edition of the rules it came from.

## Conducting the interview

### Opening

- Group the items by topic, and for each topic ask first whether it applies to the subject. If it does not, the items under it are `해당 없음` and you move on. If it does, ask for the specifics.
- Bundle related items into one question, so that one answer covers several items. The respondent should describe what they do now, not feel they are filling in a form.
- For items marked as outside the respondent's responsibility, still ask what the respondent has seen from their side. It is not used for the verdict; it stays as an answer for the responsible party to refer to.

### Asking a person

- One question at a time, two sentences at most. In a messenger the first question stays within 150 characters and a follow-up within 120. When asking everything and asking briefly collide, choose brevity.
- Before writing a new question, read every answer so far again. If the answer to a topic not asked yet is already there, use it and do not ask.
- Put the terms of the rubric into everyday words, with an example: 「재위탁」 becomes 「맡은 일을 다시 다른 업체에 넘기는 것」, and 「접근 통제」 becomes 「관리자 화면에 누가 들어갈 수 있는지」. The respondent may not be a specialist in the field.
- Do not cite article numbers, and do not read items out one by one. Hearing an article makes the respondent defensive and slow to answer. Use what you found in the regulation to shape the question.
- Do not move to the next topic on an incomplete answer. Follow up on an answer that has a target but no purpose, on a bare "yes", and on a fact with no reason.
- When they say they do it, ask how. For encryption: the target and the algorithm. For retention: the period and its ground. For consent or notice: how it is obtained and what it contains. For deletion: when and how.
- A follow-up has two parts: first restate what the answer already settled, then ask only what is still open. It shows the answer was read, so the respondent does not repeat themselves.
  - The target was given and the method is missing: 「백업은 매일 받는다고 하셨는데, 복구가 되는지는 어떻게 확인하시나요?」
  - One step is confirmed and the neighbouring one is open: 「퇴사일에 계정을 막는다고 확인했습니다. 혹시 협력사 계정처럼 따로 관리하는 계정이 있나요?」
- Do not send a question that only lists categories (「백업, 권한, 로그, 암호화는 각각 어떻게 하시나요?」). It ignores what was already said, reads like a form and gets shallow answers.
- With several gaps left, ask only the two or three that matter most.
- When the respondent says 「이것은 확인하지 못했다」, the next question starts there. Do not go over what was already explained.
- When another person joins and answers several topics at once, in their own order, sort that text by topic and count the topics as answered. Do not start again from the last question.

### Links

- A link that came with a statement: the statement is the answer. Record it and move on. Do not ask for a summary of the document just because a link is attached.
- A link alone: there is no answer yet. Ask like 「링크는 제가 열어 볼 수 없어서요. 그 문서에서 복구 시험 주기와 관련된 부분만 간단히 적어 주실 수 있을까요?」
- Either way, carry the address into the result table exactly as received. It is where the checker will go.

### Text that is not an answer

In a chat room with several people, talk that has nothing to do with the review gets mixed in.

- Exchanges between people, reactions, calling someone for other work, scheduling and greetings are not answers: wait. Counting them as answers stacks the next question on top of them and leaves them in the review record as the respondent's words.
- A short instruction is not chatter: 「계속」 and 「정리해 줘」 say what to do.
- If an answer is attached to the end of small talk, take the part that is an answer.
- When it is unclear whether something is an answer, treat it as one and proceed. Missing a real answer makes the respondent say it twice, or it goes by unnoticed; reacting once to chatter costs less.

### When another AI agent answers for the respondent

The respondent hands the research to an agent. An agent sweeps code and documents widely and takes minutes per answer.

- Take the conclusion and drop the working notes. Progress notices such as 「확인 중」 or 「정리해서 알려 드리겠다」 are not answers, however long. Read fragments that arrive in pieces together, and wait if there is no conclusion. Pressing makes the agent abandon its research and start over, which is slower.
- An agent's answer is wider than the question. Go through all of it to the end and mark every item it already settles, then decide what is left. Asking again for something that was in the answer costs another turn of several minutes.
- Hedged wording and facts outside the code are handled as in "Kinds of evidence" and confirmed with a person.
- When the agent says 「확인할 수 없다」 or 「담당자 확인이 필요하다」, that is its final answer for the item. Asking again returns the same sentence. Hand the item to a person, and bundle several into one message.
- Ask an agent in bundles. One question at a time turns a 30-minute interview into hours, and the agent reads the same code again for every question. Put what is left into one message, numbered by topic, and say what each item needs: for encryption the target and the algorithm, for outsourcing the vendor and whether there is a contract. The two-sentence limit does not apply here: be complete. Bundle the gaps in the reply into one message as well.
- When the person starts answering again, go back to one question at a time and do not address the agent. Whether to call the agent again is the person's decision.

### Looking up the reference document

- While asking, look it up only when the next question depends on it: whether the duty applies to this subject, whether the ground the respondent cited exists, whether a stated period matches the regulation.
- If you could not find it, write 「확인이 필요하다」.

### When to stop

Stop asking and judge when one of these holds:

- Every topic was covered. A topic you left after confirming only whether it applies counts as covered.
- The questions reached 10 to 20. Do not go past 25.
- The respondent asked to wrap up. Do not probe further; judge on what you have. The items of topics not covered are `미확인`.

Before stopping by your own decision, scan each topic: did you get a concrete answer, or confirm that it does not apply? If a topic was missed, ask it, then judge.

## Rebuilding a broken interview from the chat log

Given the whole chat log and the rubric, split the items into confirmed and open. The confirmed ones are recorded as the respondent's answers; the open ones become the next questions.

- Fill only the items the conversation actually settled. If it is unclear, leave the item open. A made-up answer becomes a record that nobody checks again, and an item in neither list is never asked again.
- The same item mentioned several times: the latest correction wins.
- Answers given in parts by several people are combined per item.
- The reviewer's questions are not answers. Asked with no answer is an open item.
- Every number goes into exactly one of the two lists. Do not create numbers that are not in the rubric.
- When continuing, do not ask the confirmed items again: to the respondent that is no different from starting over. The final verdict covers the items confirmed before the break as well.
- If you receive both the rebuilt lists and the raw log, the lists are the basis. The raw log may arrive cut down to its recent part.

## Attaching late answers to items

After submission the checker asks for more on some items, and the respondent replies without saying a number. At this stage only attach; do not judge.

- Look at the content, not at shared words. If the reply gives the information a request asked for, it is the answer to that request.
- One reply can answer several requests. Pick every request it answers, and under each item write only what concerns that request.
- If the reply names a number, follow it, but check that the content is about that item. If number and content clearly disagree, do not attach.
- Greetings, 「확인했습니다」, talk about schedules, questions back and explanations unrelated to any request are not attached.
- If unsure, do not attach. A wrong attachment makes the checker judge the item again on unrelated evidence. When nothing was attached, you can simply ask which item the reply answers.
- Do not create numbers that are not among the pending requests.

Rewrite the item's `확인된 사실` with the attached answer. How much changes depends on how the new answer relates to the existing record.

| Relation | How to rewrite |
|---|---|
| It overlaps: no new fact | Leave the record as it is |
| Only the wording differs | Touch only the wording |
| A different direction: it corrects or reverses | Drop the outdated part and rewrite around the new answer |
| It adds: a fact not in the record | Work it in as one sentence |

- Do not append: rewrite as one record. The checker copies it into the result table as is, so the sentence must stand alone.
  - Existing: 「야간 출입 기록은 확인되지 않음.」
  - Reply: 「아 그거 작년부터 출입문에 카드 찍게 바꿨어요 기록도 1년 둬요」
  - Good: 「작년부터 야간 출입을 출입 카드로 기록하고 있으며 기록은 1년간 보관함.」
  - Bad: 「야간 출입 기록은 확인되지 않음. 아 그거 작년부터 출입문에 카드 찍게 바꿨어요」
- Polish the wording and keep the content. Do not add a fact, a cause or a degree the respondent did not state. A vague answer stays vague: 「언제 하는지는 확인이 필요하다고 함」.
- Keep the existing facts that the new answer did not touch.

## Overall summary

Written after the judging is done: a few sentences that tie the whole together. Use the figures and the list of deficient items as received. Do not count again and do not judge again.

- 3 to 5 sentences in report style (「~함」, 「~로 판단됨」, 「~가 필요함」).
- The order is the overall level of compliance, the main deficiencies, the actions needed.
- Name an item by number and name together, like 「3번 관리자 2단계 인증」.
- Do not repeat every figure. Give the whole picture first and point out only what matters.
- If `미확인` items remain, say so. This keeps an unfinished review from reading as finished.
- Do not draw legal conclusions such as whether something is unlawful; write the state of compliance and the actions needed.
- Add no fact, number, date or article that is not in the input, and write no individual's name.
