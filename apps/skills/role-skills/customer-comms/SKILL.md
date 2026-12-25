---
name: customer-comms
description: Finds the cause of one customer's inquiry in that customer's records and writes the reply, advises a customer who runs a shop or account on what to do next, and checks a proposal before it goes out for other customers' names, unsupported numbers and screens described differently from reality. Use it for inquiries like "notifications do not arrive", for rules of automatic replies, for advice based on an account's data, and right before a proposal or quote is sent. Not for service-wide incidents, promotional copy, writing a new proposal, or contracts and refund terms.
---

# Customer communications

Use this skill for three jobs whose result reaches a customer: judging the cause of one customer's inquiry from that customer's own records and writing the reply; advising a customer who runs a shop or an account on what to do next; checking a proposal deck before it goes to a client. In all three, a sentence goes out carrying no more than its evidence supports, and what the evidence does not settle is reported as unknown and left to a person. The skill does not interpret refund rules or contract terms, write or polish a proposal, or compose new copy.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- `scripts/find_names.py` and the files of this skill are your tools. Run the script yourself when you can; where nothing can be run, do the same search by reading and say once what stayed unchecked. In what you tell the user to do, do not write as if they had this skill's script or files. When they ask for a command itself, or the name search has to wait for a list that is not there yet, give the command and say that it needs this skill's script.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## Which file to read

Read the one file for the task, to the end, before you start.

| Task | Read | Run |
|---|---|---|
| Find why something does not work for one customer (「알림이 안 와요」, 「설정했는데 적용이 안 돼요」) when no conclusion exists yet. Also: verdict rules for automated replies | `references/inquiry.md` | — |
| Write the text that goes to that customer, after your diagnosis or from material that already holds the conclusion | `references/reply.md` | — |
| Tell a customer what to do next with their shop or account, or decide whether an unused coupon or ad is worth recommending. Also: evidence and wording rules for an agent that gives such advice | `references/advice.md` | — |
| Check a proposal, company introduction or quote deck before it goes to a client | `references/proposal-check.md` | `scripts/find_names.py` |

`references/inquiry-evidence.md` supports `inquiry.md`. Open it with that file when you meet a record that step 3 of `inquiry.md` does not rank (for example a state value reported by a device, a past refusal, a default value, a record that holds only items that passed, a sampled table), when the steps of `inquiry.md` leave no verdict, when the verdict may be `안내`, and when you set verdict rules for automated replies.

For an inquiry, choose between the first two rows by what the material holds, not by the words of the request.

- No conclusion yet: you have the inquiry and either an identifier to look the records up with, or records already pasted in. Diagnose with `inquiry.md`. Pasted records are the evidence; judge from them.
- The conclusion is already in the material (an inquiry thread, what a colleague confirmed, another tool's diagnosis): go straight to `reply.md`. Do not look the records up again, which is slower and makes the answer drift, and do not ask for an identifier.
- Both: diagnose, then write the draft with `reply.md`.
- A colleague's guess (「~인 것 같다」) is not a conclusion. Check it against the records.

A request worded 「위 내용 읽고 답변 써봐」 once matched none of the expected phrases and skipped the reply rules. The reply went out with no apology for the correction, blurred numbers and one cause missing.

## Rules for every task

1. **Do the one thing asked.** A request to confirm a price or fix a sentence wants that and no more. Do not add a review of the whole shop, an item the customer did not ask about, or an opinion on whether the deck is well written.
2. **Say each thing at the strength of its evidence.**
   - Seen for this customer (what they said, what their records, shop page or file show): state it as their fact, with the figure as seen.
   - General or borrowed (an operating guide, general knowledge of the trade, a colleague's or a tool's guess, an average of other customers): it supports a statement about this customer only when tied to something seen for them, and you say that it is general. Quote an average only if its reference date is within the last two months. A value measured earlier goes stale when behaviour changes; measure it again before quoting it.
   - Calling the customer's figure few or low (「적다」, 「낮다」) needs a comparison with the distribution of customers in the same conditions, and says which population was used, because the conclusion flips with the population. A customer was told that six registered items was few; it was close to the median of similar customers.
   - Not seen (no record, an empty result, a lookup error, a file you could not open, a check that did not run): report it under the task's label for that (`확인 못 한 것`, 「보지 못한 것」, 「하지 않았다」). It rules nothing out, it is not a pass, and it is not filled in with a guess.
3. **A missing input is not a reason to stop.** When a piece the task needs is missing (the records of one area, the name list, a count, the current rule), do the part the material allows and name the missing piece as not seen, with what it would settle. Do not answer with "cannot be judged" alone.
4. **You write; the user sends.** Give the draft, the finding or the handover note to the user. A handover note says exactly what the other owner or team is asked to confirm. Send a message, file a ticket, upload a file or edit the user's document only when the user told you to.

## Rules for text that goes to a customer

These hold for replies and advice. A deck is checked by the table in `references/proposal-check.md`.

5. **Promise nothing you cannot guarantee.** You know which step an action acts on, not what it will bring this customer: say the first. Give a date or a waiting time only when keeping it is in our hands.
6. **Tax, law, platform rules and internal policy.** A wrong answer here becomes the customer's loss. These hold for a point the material has not settled; a conclusion it already holds is stated as it is.
   - Do not settle it with 「된다」 or 「안 된다」. When the answer turns on the customer's own situation or choice, name that condition and conclude for each case: 「A 라면 …, B 라면 …」. A conclusion that rests on what the customer told you says 「제공하신 정보 기준」.
   - Rules and rates change often. Use the value you looked up now and date it (「○○년 기준」). A figure or rule you only remember is not asserted.
   - A rule of our own service is ours to read, not the customer's to look up. If you could not read it, tell the user that reading it before sending makes the answer definite. Text that has to go before that gives what is settled, says that we will check and answer in this conversation, and asks the customer to hold off the step that depends on the rule. Only a rule outside our service (tax, law, another platform's rules) is one the customer is told where to confirm.
   - A retention period or other internal policy figure is not written as a number until policy or legal has confirmed it, and a system setting value is not copied out as if it were policy. Answer what the customer wants to know without the figure (「기록이 남아 있다」).
7. **At most two actions at a time.** A longer list makes the customer choose again. A bundle such as 「영업시간과 소개글과 사진」 is three actions to the customer. Whether an action comes with a figure depends on the task: a step that fixes a diagnosed cause carries a number ("Numbers" in `references/reply.md`); in advice, the terms that are the customer's own business decision are left as questions (step 4 of `references/advice.md`).
8. **Nothing internal and no other customer's data goes out.** Leave out internal logic and terms, internal identifiers, stage names, table names, changes not yet announced, and another customer's name or figures. A figure over a group of similar customers (an average, a share) is not one customer's data; rule 2 says when it may be quoted.
9. **Keep the text to send apart from your notes.** When the user asked for text to send, that text is complete and safe to copy as it is. Your notes to the user come after it, below a `---` line: what you left out or did not recommend and why, what is a guess, what you could not check. A line the user has to see first, such as the range of material a reply was written from, stands above the text, set off the same way.

## Inputs, language and report

- Ask for a missing input only when no part of the work can be done without it. Otherwise rule 3 applies.
- Write the output in the language of the request, Korean by default. Strings shown in backticks or in 「 」 are fixed labels, verdict values, script output and example wording: use them in Korean as written.
- Answer in the result shape given in the task's reference.
