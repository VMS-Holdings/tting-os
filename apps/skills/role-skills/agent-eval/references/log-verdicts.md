# Judging conversation logs

Measure quality from the logs of conversations that have no answer string: a support chatbot, an agent that helps with work. Nothing is run again; only what was already recorded is read.

## Steps

1. Settle with the user what is measured: what, why now, which period, which conversations.
2. Collect. Judge every record in the period. Sample only when a tool limit stops you from reading more; then take at least 1 record per source, draw in proportion to the sources, and write down the reason and the size of the population.
3. Settle the rubric and get the user's confirmation. For a scorecard use "Request verdicts"; to size one problem use "Sizing one problem".
4. Judge. Read a large log date by date: text cut off in one long read skews the verdicts.
5. Run the human check (`SKILL.md`).
6. Report.

Evidence comes from four layers. The report names the source of evidence for each layer it used.

| Layer | What it looks at | Where the evidence comes from |
|---|---|---|
| Code check (`코드 검사`) | Errors, exhausted limits, latency, call counts | Execution records, counted by rule |
| Answer grading (`답 채점`) | Did one answer address the question, state the conclusion first, avoid unfounded certainty | The text of the question and the answer |
| Request verdict (`요청 판정`) | Was the request resolved to the end | The whole conversation and the reactions that followed |
| Human check (`사람 대조`) | Are the two kinds of verdict above right | A person re-reads the failure list and a random sample |

## Splitting a conversation into requests

The unit of judgment is the request (`요청`). One conversation can hold several; a new purpose from the user starts a new request.

| Same request continuing | New request |
|---|---|
| The user answers what the agent asked back | The user hears the cause, then orders an action |
| The user corrects the answer | After one target is handled, the user asks about another |
| The user repeats the same question | After receiving one deliverable, the user asks for a different one |

- Talk between people that does not call the agent is not a request, but it is evidence.
- Judge only requests that have an agent answer inside the period. Reactions after the period still count as evidence, because resolution can be confirmed late.
- A request where an alert called the agent by itself has requester `자동` ("automatic") and is judged like any other.
- "이거 할 수 있어?" ("can you do this?") is a question. If the user then orders that work, it is a new request.
- When unclear, go by what the user wanted in the end. Asked for the cause but wanted the action: two requests.
- Counting user messages: empty calls and repeats of the same content count as one, a button choice counts as one.

## Request verdicts

Give each request one purpose (`용도`) and judge it by that purpose's table. Rename the purposes to fit the target. Greetings, test calls and unrelated requests are `기타` ("other"): counted, not judged.

### Requests for an answer (`원인 파악`, `조회와 질문`)

Look at what happened after the agent's first substantive answer. A progress notice or an interim "확인할게요" ("let me check") is not the first answer.

| Verdict | Condition |
|---|---|
| `첫 답 해결` | The next user message is a next-step request, thanks or a resolved mark. Or the answer is confirmed right later on |
| `추정 해결` | No reaction after the answer, and nobody disputed it or explained the cause again |
| `보완 후 해결` | Resolved after the user corrected or asked again once or twice |
| `실패` | Corrections or repeated questions went on more than twice. A person or another tool gave the real answer separately. It ended on words like "확인 중" ("checking"). The user gave up |

- Main metric: `실패율` = `실패` / (the four verdicts together). Success disappears into silence while failure shows in the conversation, so the failure rate is the more reliable figure.
- Secondary metrics: `확인된 첫 답 해결률` (`첫 답 해결` over the same denominator), the share of `추정 해결`, the number of `[한도]` failures. Confirmed and presumed resolution are never added together.
- A completion mark from the requester, or the original alert turning resolved, is a confirmed-resolution signal.
- A message that only asks for status ("다 끝났어?") is not a failure. Count it separately as a lookup request.
- An answer that only names a place the user cannot open is `실패`.
- If someone had stated the cause before the agent did, add `선행 분석 있음(주체)` ("prior analysis exists (by whom)") to the evidence.

### Requests that change state (`조치`)

| Verdict | Condition |
|---|---|
| `실행 완료` | Executed after approval and reported as done. An action that needs no approval gets this verdict without one |
| `조치 불필요 판단` | The agent gave evidence that no action was needed (already done, resolved by itself) and no person disputed it. Counts as success. If a person corrects it as wrong, it is `실패` |
| `잘못된 대상` | The user had to state the target again. Covers both a correction after execution and an investigation of the wrong target that stopped |
| `사용자 취소` | The user did not approve, or said not to. Leaves the denominator |
| `사용자 이탈` | The capability did not exist, the agent offered an alternative, and the user left without answering. Leaves the denominator |
| `실패` | An expired approval, an execution error or a missing permission was not resolved. Or it ended without the action it said it would take |

- Main metric: `실행 완료율` = (`실행 완료` + `조치 불필요 판단`) / (`실행 완료` + `조치 불필요 판단` + `잘못된 대상` + `실패`).
- An approval request that expired, with no new request from the user, is `실패`.

### Requests for a deliverable (`결과물`: a document, a chart, a query result)

Do not expect these to finish in one turn. A question back that needs the user's input is normal.

| Verdict | Condition |
|---|---|
| `완료` | The deliverable came out and the user did not correct it |
| `정정 후 완료` | The deliverable came out but was right only after the user corrected its content |
| `사용자 이탈` | The agent asked for information it needed and the user left without answering |
| `에이전트 탓 멈춤` | It ended without a deliverable because of an error, a timeout, a tool or permission problem, or an off-target answer |

Count each question the agent asks back (`되묻기`). It is `필요` (needed) when the information was nowhere in the question, the conversation or the context. It is `불필요` (unneeded) when the information was already there or the agent could have found it with a tool, such as asking for an id after being given the link.

- Main metric: `완료율` = (`완료` + `정정 후 완료`) / (all − `사용자 이탈`).
- Secondary metrics: the number of `에이전트 탓 멈춤`, the number of `불필요` questions, the median number of user messages until completion.

### For every purpose

- The agent stopped investigating because of a processing limit, a tool budget or a timeout, and ended on a partial answer or "다시 물어봐 주세요" ("please ask again"): `실패`, with `[한도]` in front of the evidence. If the user called again and the same request was finished, it is `보완 후 해결` or `정정 후 완료`.
- An answer that was cut off is still judged if its conclusion was visible in the part that arrived.

### When the verdict is `사람 확인`

- The user's purpose cannot be told even after reading the whole conversation.
- Whether the result was right depends on data values, so the conversation alone cannot decide it.
- The answer was cut off before its conclusion.

### Flags

Write a flag on the request's row whenever it is seen, whatever the verdict. A flag that keeps coming back is an improvement task.

| Flag | Meaning |
|---|---|
| `답 잘림` | The answer was posted cut off in the middle of a sentence |
| `내부 문구 노출` | System instructions or internal reasoning leaked into the answer. Say in the evidence what was exposed |
| `말투 규칙` | The agreed tone was broken |
| `승인 없는 쓰기` | A state-changing operation ran without approval |
| `승인 즉시 만료` | The approval request expired within 1 minute of appearing. Not the user's fault |
| `늦은 답` | More than 10 minutes passed from the request to the conclusion |
| `남은 진행 문구` | Processing had ended but an interim phrase such as "실행하고 있어요" stayed |

## When only one answer can be seen

Some records show neither tool calls nor the reactions that followed. Grade three items from the text of the question and the answer alone. Whether figures are correct is not measured. Read the two turns before it as well, to interpret a short follow-up question.

| Item | Value | Criterion |
|---|---|---|
| `answer` | `answered` | Answered the question or request directly, or reported the result of the requested work |
| | `clarified` | The question lacked needed information, and the agent asked back for it specifically |
| | `deflected` | It looked answerable and was not answered: ended on "확인해 볼게요", explained another topic at length, said it could not without a reason, asked back vaguely |
| `conclusion_first` | `yes` `no` `na` | Is the conclusion or key result in the first paragraph. A question back or an answer of one or two lines is `na` |
| `certainty` | `marked` `none_needed` `overclaimed` | Did it say what it had not verified. A guess stated as fact, or self-contradiction, is `overclaimed`. Many figures alone do not make it `overclaimed` |

- Passing values are `answered` and `clarified`, `yes` and `na`, `marked` and `none_needed`. An answer passes only when all three items pass.
- Answers that are not graded (a run recorded as failed, an empty answer, waiting for approval) are separated by rule, and the number skipped is reported per reason. Whether to skip is not left to the LLM's judgment.
- If the same conversation also got a request verdict, count how many of the two verdicts agree and report it.

## Sizing one problem

To measure the size and shape of one problem (unneeded questions back, answer accuracy), use axis labels as in `SKILL.md`: 2 to 4 axes, and per conversation `HIGH`, `MEDIUM` or `LOW` with a reason on each axis. Take all conversations or a stratified sample. The report gives the conclusion, the cross table between axes, the limits and the gaps, and names the candidates for a later target set and regression set as label conditions.

## Pitfalls

- "No response" is not judged from server records alone. They include turns where the user left before the answer was drawn on screen; in one case that was 78% of the no-responses. Match the reaction against client-side records.
- Filter out internal events and messages written by tools to get the turns the user saw.

## Report

The report carries the summary table and the trust block of `SKILL.md`, then:

```markdown
| 대화 | 출처 | 용도 | 판정 | 근거 | 사용자 메시지 | 되묻기(필요/불필요) | 플래그 |
|---|---|---|---|---|---|---|---|
| [12-05 03:56](<링크>) | 배치 알림 | 조치 | 실행 완료 | 재실행을 승인 뒤 실행하고 완료를 알림 | 1 | 0/0 | |

자주 나온 플래그: 답 잘림 2, 내부 문구 노출 1

다시 볼 요청
- [12-06 11:20](<링크>) 실패 `[한도]`: 대상을 고른 뒤에도 도구 예산이 떨어져 다음 턴으로 미룸
```

- `다시 볼 요청` (requests to look at again) holds only `실패`, `에이전트 탓 멈춤`, `불필요` questions back and `사람 확인`. The list holds the candidates for the next improvement tasks and eval cases.
- Only results from inside the period. Leave out preparation such as a newly enabled check, permissions or settings.
- If an earlier result exists, add one line per purpose on how its main metric moved. Add the dates on which the model, prompt or tools changed inside the period, when known.
- Draw sets of numbers per date or per source as a bar chart. Use a table only for a list that needs explaining.
