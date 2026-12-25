# Documents that are not a results report, and converting a document you were given

## First: when is this document opened, and to do what

The same material gets a different structure depending on when the document is opened and what people do with it. Decide by the verb of the request, not by the file format, the title of the material or the meeting date. If the user fixed chapters or an order, that comes first.

| The request says | Use | Structure |
|---|---|---|
| We go through it together on screen, review the items one by one, check while taking it over | Run-through (`진행용`) | Keep the running order and the items that need their own stop. Show who shares which status and what is checked now |
| Turn this document into one for sharing, make it easier to read | Conversion (`변환`) | Group and split analysis and explanation by the reader's questions. A document whose running order or whose ownership of work items matters keeps that structure |
| Sum up the meeting, summarize the decisions, analyze the outcome, retrospective | Outcome summary (`결과 정리`) | Rearrange around decisions and reasons, alternatives put on hold, follow-up work. The reader can trace each conclusion to the item it came from |
| A first proposal, a first explanation of an implementation, a new policy draft | New text (`새로 쓰기`) | Build the structure from what the reader has to do. Keep the facts of the material you consulted apart from the proposal |

- A document handed over with only 「이것도 만들어 줘」 is a conversion. The words 「회의록」, 「공유」, 「정리」 alone do not make it an outcome summary.
- Ask once which moment the document is for only when run-through and outcome summary collide and the structure would differ a lot.
- When both are asked for, leave the run-through body as it is and add the confirmed decisions and follow-ups as a section of their own. What is confirmed only by a transcript attached after the meeting is not mixed into the run-through body; it stands apart with its point in time.
- In a run-through and in a conversion by work item, every unit whose owner, schedule, status, scope or judgment can change on its own gets a heading. Several work items under one goal are not merged into one paragraph, one table row or a list of links. Keep the units, then rewrite the text inside them.
- An incident-response procedure being converted keeps its order and its stop conditions. The same content written up as a retrospective is grouped by cause and by prevention.

## Who writes to whom

When the reader or the role is unknown, take the viewpoint the material shows and what that reader can be assumed to know. If that assumption changes the result, say so when handing over.

| Writer and text | What the reader wants to find out | What the body cannot miss |
|---|---|---|
| Meeting facilitator | Which work item do we check now, and with whom | Per work item: status, owner, schedule, evidence to check, points to discuss |
| Someone sharing a meeting's outcome | What was decided and who takes over | Decision and reason, open items, owner and schedule |
| Policy writer | What applies in which case | Unit of application, conditions and exceptions, scope of enforcement, ruled cases |
| Product planning | Can design, development and QA agree on the scope to build | The user who met the problem and the situation, the present path and where it blocks, cost per option, grounds for the choice, permissions and empty states, done criteria, open questions |
| Results report from operations or analysis | Can the team judge what to widen or stop | Target and actual, observation period, sample and denominator, comparison conditions, where it differed from the expectation, other hypotheses and how to check them |
| Tech share among developers | Can a colleague find the code, reproduce it, or change it safely | Entry point, input values, owner of the data read and written, the real sequence, boundaries and failures, baseline version, control, side effects of the proposal |
| A developer sharing with the product team | Can planning and QA tell the symptoms apart and rule on them | What the user did, the visible change, cases where the same conditions gave different results, plain explanations of terms, affected scope and order of inspection |
| Retrospective by the person who handled an incident | Can cause be told from guess, recovery from prevention | How it was found, who was affected, the record in time order, grounds for calling it the cause, what was tried to disprove it, values checked after the fix, remaining risk |

When developers and other functions read together, the situation and the result come first and implementation detail follows later in the same section. When one reader searches by symptom and another by function name, the heading carries the symptom and the body of that section the exact name.

## Same material, different first sentence

The same record opens differently in each kind of document, and each kind answers different questions afterwards. The record here is from a food delivery app. A customer finished paying. The order never appeared on the restaurant's terminal. The app showed 「조리 중」, so the customer could not cancel.

| Document | First sentence | Questions answered after it |
|---|---|---|
| Proposal for approval | `가게에 전달되지 않은 주문은 손님이 바로 취소할 수 있게 하는 안을 제안해요.` | Who loses what. Which options exist. How much cost and risk is accepted |
| Requirements to build | `가게 단말기가 주문을 받았다고 응답하기 전에는 주문을 「접수 대기」로 두고 취소 버튼을 보여 줘요.` | Which signal decides. What happens without a response. Which state passes |
| Explanation for developers | `결제가 끝나면 가게의 응답과 상관없이 주문이 「조리 중」으로 바뀌어요.` | In which step does it first go different. What happens when one condition changes. Side effects on other requests |
| Team tech share | `가게가 주문을 받지 못했어도 앱에는 조리 중이라고 보일 수 있어요.` | Which steps lead from what the user meets to the implementation. What each role checks |
| Results report | `시험하는 동안 결제는 끝났는데 가게에 주문이 전달되지 않은 사례가 있었어요.` | In which period and population was it observed. Is there a denominator for a frequency. What is checked next |
| Incident retrospective | `가게에 전달되지 않은 주문을 손님이 취소할 수 없었어요.` | Who was affected and until when. How it was found and mitigated. How prevention is verified |

When the cause is not certain, write the confirmed difference first and the test that would separate the causes after it.

## Rules per kind

### Proposal

- Look separately for evidence that the problem really occurs and evidence that the proposal works. A failure record supports only the first. The second needs its own test.
- Compare every option by the same criteria, including leaving things as they are. Keep conditions that have to be met apart from preferences about cost.
- Keep the time that can be spent apart from the estimate of the time it will take. When unknown, write who has to check what before a choice is possible. Leave the matters to decide, what is out of scope this time, and the conditions for calling it a success or stopping it.
- Without an interview, do not quote what users think and do not assert what they feel.

### Incident retrospective

- A retrospective keeps apart: the trigger, the condition that was weak, the impact, detection, mitigation, confirmation of recovery. The first signal noticed and the moment the impact really began are also two things. Order in time alone does not establish a cause.
- A temporary mitigation and the work that keeps it from happening again are written separately. A prevention item carries the owner and the verification method that were really decided; what was not decided is written as undecided.

### Meeting and review records

- Keep apart: owner and collaborator, planned and done, target date and earliest start, proposal and decision.
- 「이번 주」 is not moved to 「다음 주」. Turn it into a date only when the reference date is known.
- The person who spoke is not the owner. A reaction emoji is not an approval. A proposal or an open item does not become an approval.
- Different schedules per role do not become one fixed deadline. 「기획은 화요일까지 정리하는 것이 목표이고 개발은 빨라야 목요일에 시작한다」 stays as it is.
- A work item that only shares its status is still an item of its own. Show the name of the work and its status first, then why it is in that status and what changed since the last share. Points to discuss appear only where something blocks now or options exist. With no visible fork, do not make up a question; a question you propose is marked as a proposal.
- An outcome share starts with who decided what, and why. The next action that was fixed, its owner and its due date stand with it. A meeting without a decision shares the observations and the issues left.
- When a figure in the body and in an attachment differ, compare the time and scope of aggregation. A difference that cannot be resolved stays visible.

### Policy and operating standard

- State the reference date, the version, and who and what it applies to first.
- Units and upper limits, 「초과」 and 「이상」, 「그리고」 and 「또는」 stay as the source has them. Headings state the real relation too: 「하거나」 when one condition is enough, 「두 조건을 모두」 when both are needed. Allowing and forbidding use separate verbs.
- A boundary case that differs in one condition stands next to the rule.
- Made-up examples and proposals are kept apart from the rule in force. A document about a change separates the present standard, the proposed change and the open issues. A proposed change without an effective date is not written as settled.

## Converting a document you were given

- Where the source says 「몇 절 참조」, 「앞과 다르면 우선」, 「이후 변경」 or 「별첨대로」, open that place and write the real condition into the body. Do not stop at 「기존 안내와 다르면 부록 우선」: write what the appendix says, with the day the period starts, the action that has to happen before it ends and the exception, as in 「결제일부터 7일 안에 해지하면 전액 환불해요. 한 번이라도 재생했으면 환불되지 않아요」.
- Where conditions diverge, compare per item the draft, the final decision that is stated, the scope and the exceptions. Being written later does not make a proposal final. If the old condition has a reason to be shown, split the columns into 「초안」 and 「적용한 기준」.
- A new title does not lose what is measured. 「무료 배송 기준을 낮추면 주문이 얼마나 늘까」 turned into 「배송비 정책 검토」 no longer says what is measured. 「담당자가 후기를 읽었나」 and 「후기를 반영했나」 are different questions.
- An effect that was not verified stays a hypothesis. Where you add an example of your own, say right there that it is made up.
- When section numbers are carried over, check that they point to the same content in the new table of contents.
- Compare once from the source's start to its end, and once from the finished text back to the source. Keep what the source itself says apart from what a linked document says.

## Where chapters split and where evidence goes

- A chapter is one independent question and its answer. Two subjects that need different decisions are two chapters. When one judgment needs two different answers, they are two subheadings inside one chapter.
- If the explanations under two subheadings could be swapped and still make sense, draw the boundary again. Looking at the same figure again per weekday does not earn a subheading.
- No long summary of both answers before the first subheading. The opening of a chapter says how the two answers connect.
- Table columns hold only short values compared by the same criterion. If every cell needs a reason and a follow-up, that content moves to the body.
- Several tables that recheck the same answer are collected in one place at the end of the chapter. The source's table titles are not lined up as subheadings.
- A row of one-line proposals: connect each action to the problem it reduces. If you wrote 「먼저」, check that the source gives the reason it comes first. Do not create a priority or a causal link the source does not have.
- A row of investigation notes: connect the range that was measured to the interpretation that range allows, and write how the population left out narrows the conclusion.
- The ending says who changes what first, the effect expected and the cost and risk accepted, and what the deciding person has to settle.
