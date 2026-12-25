# Building and running an eval set

An eval set (`평가셋`) is a set of cases (`사례`) that sends the same utterance again to the chatbot or agent under evaluation (the target, `대상`) and gets a fresh response. This file covers three things: collecting cases into rows, replacing tool calls with mock responses (`가짜 응답`), and checking whether a run can be trusted. Versions, transitions, human review and the decision are in `references/change-check.md`. Grading conversations that already exist needs no mocks: `references/log-verdicts.md`.

## Steps

1. Fill in the collection plan and get the user's agreement. While a blank remains, run no query.
2. Look at the sets that already exist. If the same set exists, use it again or refresh it, and drop from the candidates the conversations (`case_id`) already in it.
3. List every tool the candidate conversations really called and sort each into one of the five tool classes.
4. Settle the cases, extract their conversation records without truncation, and build the case rows as "Loading mocks" says.
5. Run the checks before registration and register the cases disabled. Enable them after review.
6. Run as "Running" says, then go through "Before trusting a run".

## What goes into the two sets

| | Regression set (`회귀 묶음`, `regression`) | Target set (`고칠 묶음`, `target`) |
|---|---|---|
| Lifetime | One per target, built up and used again for many changes. Refresh it every quarter. When a deploy or a policy revision changes the structure, replace it with conversations from after that | New for every change |
| Material | Conversations that were handled normally: only those the log verdict rated good and the user reacted well to. `동등` can be measured only against a clear reference point | Conversations the log verdict gave a problem label |
| Selection | Follow the topic shares of real use and pick cases that represent the distribution. Only then can "overall quality held" be said | Pick cases far apart from each other, so that the edges of the problem show |
| Written per case | The route the original conversation took (agent, tools) | One line of expected behaviour |
| Size | 30 or more, 3 or more per topic. With 30, zero worsened cases reads as "worsening rate under 10%" | 50 to 70. At that size a resolution rate near 80% reads within about ±10%p (near 50%: ±12 to 14%p) and a person can still review every case |

## Collection plan

Fill in this plan (`수집 계획`) and agree on it before any query runs. Ask the user what is being fixed and why, the expected behaviour and the target sizes. Fill in routes, distribution and candidate counts from the material and ask only for confirmation. The agreed plan goes unchanged into the `묶음` section of the change report (`references/change-check.md`).

| Item | What to fill in |
|---|---|
| Target and versions | Which target, drawn from which version, to be run on which version |
| Period | Only after the last deploy or policy revision that changed the structure |
| Exclusions | Bot errors and timeouts, test conversations, internal users, conversations left by earlier experiments |
| Conditions | A filter expression the team can open again on the same screen, and the query text that carries the same conditions |
| Turn to send again | The first turn by default. For another turn: can the tool responses up to that turn be loaded as mocks |
| Tool classes | Has every tool the candidates called been sorted into the five classes; which class does a tool seen for the first time belong to |
| Edge of the problem | Which combination of labels is "this problem"; do borderline cases go in |
| Reproducibility | Does sending only the first turn reproduce the problem; is the context it needs loaded with it. If the problem shows only after several turns, load the earlier turns as history |
| Variety | The distribution of subtypes (topic, entry route, utterance length). If one group is over 60%, draw by stratum |
| Expected behaviour (`기대 동작`) | One line per case of the target set. Left empty, the verdict is at the grader's discretion |
| Reach of the change | Write the parts the change touches. The regression set gets cases that pass through those parts but have nothing to do with the problem (`adjacent`), and a few that do not pass through them (`unrelated`). When the regression set is first built, include every main route; per change only `path` is marked again |
| Baseline | When v1 runs, also measure latency, cost and the pattern of tool calls |
| Pass criteria | Target set: resolution rate of __% or more among the reproduced cases. Regression set: at most __ worsened cases, median latency within +__ seconds, cost within +__% |

If any of the following holds, do not settle the set; go back to the agreement.

- One group is over 60% of the set.
- A case of the target set has no expected behaviour.
- A deploy or a policy revision falls inside the period.
- There are 0 `adjacent` cases.
- The same `case_id` is in both sets.
- A person picked a case by hand. Cases picked without a rule are the ones that show the hoped-for result.

A settled set is not changed, even when the result is bad. Cases to add form a second set that is evaluated separately.

## The five tool classes

The target's answer depends on the user's state. If only the first utterance is sent again, the target answers from the test account's state, and that is a different conversation from the original. Do not construct a new state. Load the responses the tools returned in the original conversation, as they were, so that the state of that user at that time is reproduced. Put every tool the candidate conversations called into one class.

| Class | How to tell | Handling |
|---|---|---|
| Internal control (`내부 제어`) | No effect outside: handing over between agents, reading and writing session state, calling a subagent, saving memory | Run as it is |
| User-state lookup (`사용자 상태 조회`) | The result differs per user: order history, subscription status, refund progress | Replace with a mock |
| Search and policy (`검색과 정책`) | Knowledge that does not depend on the user: help search, the policy list and policy text | Call for real. The knowledge is part of the target, so it has to answer with today's content, and the evaluation also checks that a fix to the knowledge shows up |
| State-changing call (`상태를 바꾸는 호출`) | A real user is affected: cancelling a booking, connecting to a human agent, filing an inquiry | Replace with a mock. Never put it on the list of calls allowed to go out for real |
| UI | A question back, buttons, a list. When it is called the turn ends there | Do not replace. Whether it was called is what the evaluation looks at. To see what follows the user's choice, load the earlier turn as conversation history |

- Search results that differ from day to day cancel out when both versions run at the same time.
- Find out first what the runner does with a call that has no mock. Some block it and end the case as failed (strict, `엄격`); some let it go out for real (loose, `느슨`); for some, loose is the default.
- A target that has state-changing tools runs strict, with only search and policy on the list of calls allowed for real. If it has to run loose, give every state-changing tool a mock, and give the tools that were not called in the original conversation an empty response too.
- A tool whose class cannot be decided goes on the mock side, and the user is told it is a tool to add to the classification.

## Loading mocks

- Take the tool responses of that turn of the original conversation, in call order, and load them unchanged. After field selection and masking of personal data, that is the shape the model really saw, so it is the most faithful. A tool called several times gets several entries, in call order.
- Do not cap the length when extracting records. A long lookup response that was cut breaks the mock. A response that does not parse as JSON, or whose length equals the cap used for extraction, counts as truncated: fetch it again or drop the case.
- If the changed version calls a state lookup more often, strict mode blocks the extra call. Duplicate the last response to leave room.
- A date that carries meaning (expiry, payment, filing) is stored relative to the run time and computed when the case runs. A fixed date changes the state as time passes, into "a subscription that already expired". A value that means the far future may stay fixed.
- Check where the mock is inserted. If the tool's post-processing also runs on the mock, load it in the shape of the original API response. Loaded in the post-processed shape, the post-processing cannot read it and the value comes out empty.
- For a tool whose post-processing filters by the requester's id (own orders, own inquiries), the user id inside the mock has to equal the case's `user_id`. Otherwise the record is filtered out as someone else's.
- Replacing a tool that bundles several steps skips every step inside it: UI steps such as buttons do not run and no per-step record is left. To see the later part for real, put the mock on the one step that must be replaced, and confirm from that step's output that it was used.

When there is no original conversation and the mock has to be written by hand (a hypothetical state, a run on another target):

1. Read the tool's post-processing code to see which fields it uses.
2. Look up one or two real responses to confirm the fields and the format of the values. Use read-only tools. If authentication headers come back with the result, do not copy them.
3. Build the mock in that shape and write every made-up value (a fake order number, a guessed category) in the case's `description`.

A guessed mock makes the target look better or worse than it is. Once a field that real responses contain was left out, and the target looked worse. Once the history memo was assumed to hold a reason while real memos held only a processing number, and the target looked better.

User ids:

- `user_id` is fixed to the test account of the environment where the case runs. The mocks reproduce the state, so it need not be the original user, and no real user's id stays in the set. The original user is found through `case_id`.
- Use the original user's id only when tools that are not mocked also have to run on that user's state. A state-lookup tool without a mock then reads that user's real data and leaves it in the conversation record; the text of a real inquiry history ended up in a record that way. So cover every state-lookup tool with a mock, cover tools that have nothing to do with the case with an empty result ("주문 없음"), and check that test mode is on for state-changing tools.

## Case row

If the runner has its own field names, carry the values over under those names.

| Field | Meaning |
|---|---|
| `case_id` | Id of the original conversation. Links results across versions and tells whether a conversation is already in a set |
| `set`, `path` | `target` or `regression`. For the regression set, `adjacent` or `unrelated`; `path` is marked again for every change |
| `message` | The utterance to send again |
| `context` | The state when the conversation starts |
| `user_id` | The test account of the environment where the case runs |
| `mocks` | Mock responses `[{"name": "<tool>", "output": <response>}]`. The order of the array is the call order |
| `mock_mode`, `allow_live` | Strict or loose. Under strict, the tools allowed to be called for real |
| `seed_history` | Earlier turns. Loaded only on the first turn of a new conversation |
| `expected_behavior` | One line of expected behaviour: the facts that have to be in the answer and the statements that must not appear ("환불 시점을 단정하지 않는다"). The grading rubric reads this field |
| `description` | One line on the situation the case reproduces. Not used as a criterion. Made-up values are written here |
| `topic`, `route` | The topic. The route the original conversation took and the tools it called |
| `enabled` | False at registration, true after review. A broken case is disabled, not deleted |

## Checks before registration

- None of the six conditions at the end of "Collection plan" holds.
- Mocks: no truncated response, room in the number of calls, no state-changing tool on the list of calls allowed for real.
- Open 3 to 5 rows and see that the response text was loaded verbatim.
- For a set built from a list someone else wrote, check that each utterance matches that user's real lookup values. An utterance once named one product while the lookup held another. If they do not match, fit the utterance to the data and tell the person who made the list.
- Run 1 case and see that the mock is used.
- After writing many rows at once, read back what was stored and compare it by machine with the file you built; copying by hand goes wrong easily. Keep the cases disabled while fixing them, or the evaluation runs on half-fixed mocks.
- Check whether the evaluation tool copies the set when it imports it. If it does, a changed set has to be imported again to take effect.
- Record the set name, the agreed plan, the query text and the tool classification in one place in the report document.

## Running

Send the stored cases as they are. Cases are not chosen or edited during a run. Settle these before starting:

- Environment: is the set stored in the same environment it runs in. Cases made for the test environment have the wrong `user_id` in production. If a case holds an id that is not a test account, tell the user before running and check that the case's mocks cover every state-lookup tool.
- Cases: by set name or by a list of cases, enabled cases only. Show once the number retrieved and its distribution per mark, then go on.
- Versions: two when the run is a comparison.
- Follow-up turns: if utterances follow the first one, every case gets the same script.
- Cost: each version calls the model cases × turns times. Above 50 cases, state the count and the rough cost and get confirmation.

During the run:

- Send the cases one at a time, in order. Sent all at once, rate limits and cost are hard to watch. Skip a case that fails and write the reason in the table.
- Do not change the utterance, the context, the mocks or their order.
- Send the case marked as a test conversation. Some tools accept mock settings only in test conversations.
- Whether a mock setting carries over to the next turn differs per runner. Where it applies to one request and is not kept in the conversation, a turn sent without the setting calls the real tool. Check the tool responses recorded for the second turn; if the setting did not carry over, load the same setting on every turn.

## Before trusting a run

Write one row per case. The values show the shape.

```markdown
| 사례 | 묶음 | 발화 | 응답 | 대화 기록 | 가짜 응답 | 비고 |
|---|---|---|---|---|---|---|
| c-1042 | target | 환불이 아직 안 들어왔어요 | 접수일과 예상 입금일을 안내함 | <링크> | 쓰임 | |
| c-1077 | regression | 구독을 해지하고 싶어요 | (글 없이 해지 버튼만 냄) | <링크> | 남음 | v2 가 결제 내역 조회를 한 번 덜 부름 |
| c-1101 | regression | 배송지를 바꿔 주세요 | | | | 실패: 가짜 응답이 없는 주소 조회가 막힘 |
```

The `가짜 응답` (mock) column takes one of four values.

| Value | Meaning | What to do |
|---|---|---|
| `쓰임` | The loaded mock appears unchanged in the record of tool responses | |
| `실제 호출` | A tool that had a mock returned a real response: the setting was missing | Fix the setting and run again |
| `남음` | A mock was left unused | Write the cause in `비고`. If this version called the tool less often, it is a difference in the call pattern. If it is a duplicate added for room, leave it |
| `없음` | No mock was loaded | |

A run is finished only when the use of the mocks has been confirmed; having sent them does not show whether a setting was dropped. Use the result when this column is filled for every case that loaded a mock and `실제 호출` is 0. When two versions are compared, use the review table of `references/change-check.md` and add this column once per version. Then check the following.

- If a case failed because a call was blocked, fix the tool classification and submit again. The cases stay as they are.
- For a case that ended without a response, read the run log before blaming the change. A model rate-limit error once arrived after the response had started, and the case ended silently. A response with empty text is not a failure in itself when the target answered with a UI tool alone; judge the UI it showed against the expected behaviour.
- A case that got worse in a single run is run again 2 to 3 times with both the changed version and the version before it, to tell the version from noise in the response. How far verdicts move when the same input is run again is in `references/change-check.md`, "When wording changes".
- Both versions are graded by the same grader. If the grader changed, grade the earlier version again. Some tools overwrite the earlier labels on re-grading, so download the results first.
- A case the automatic grader labelled anything other than `HIGH` is scored again by a person or another agent against the response, the tool calls and the lookup values. Four misjudgments have occurred: the grader faulted a word that was not in the answer; it took equal values for different ones; of two user types it applied the criterion of the wrong one; it marked down buttons and handovers that the guidance prescribes as "요구되지 않음" ("not required"). If the same misjudgment repeats, fix the grading prompt and grade again. This re-scoring filters out grader errors; the human check of `SKILL.md` is a separate step.
- Compare between versions how often the tools that were not mocked were called. In a version with a different model, the cases showing the inquiry button went from 3 to 13.

## Running the set on another target

When a set built for one target is run on another target that takes the same inquiries, keep the utterances and the expected behaviour and rebuild the tool side for the new target.

- Kept: the utterance, the earlier turns (only an agent name written in them changes to the new target's), the facts and the forbidden statements of the expected behaviour. Put in front of `description` which target and which case it came from.
- Make a tool mapping table. List each piece of information the original target read and fill in which tool of the new target supplies it. Confirm with the post-processing code and one real response.
- For the mocks, put the state values into the shape of the new tool. Rename the buttons and actions in the expected behaviour to the new target's names. Remove or mark buttons the new target does not have.
- A case whose expected behaviour cannot be met because the new target has no way to get the information gets 「조회 불가: <정보>」 ("cannot look up: <information>") at the end of `description`. A low score then visibly comes from a missing tool. Report the empty cells of the mapping table to the owner of the new target, with what the target would need to receive to meet the expected behaviour.
- Run one or two converted cases and check three things: the mock came back unchanged, no state lookup without a mock was really called, the relative dates were computed.

## Notes kept per target

- Keep the tool classification and the pitfalls learned in one place per target and use them for the next set. Only tools seen for the first time are added.
- A rule that leans on the runner's behaviour (whether mocks carry over between turns, where they are inserted, the default mode) carries the date and the case with which it was confirmed. That is what makes it possible to check again when the behaviour changes.
