# The contract for a subagent

A subagent that gets stuck answers the way it would answer a person: it adds a greeting, asks which way to go, and leaves out without a word the values it could not get. Its output is read by a parent agent, so parsing breaks, and nobody is there to answer the question, so the work stops. Weaker models do this more often. The contract is the text that closes these gaps in advance. It is pasted into the subagent's prompt as it is. The template below is written for a subagent that looks up values, collects them and returns them.

## Steps

1. Write down who reads whose output. Every agent whose output another agent reads gets the contract. The agent that answers the user does not. Sentences meant for a user (polite forms, disclaimers, where to check) are written by that agent only.
2. Settle the items under "What to decide".
3. Fill in the `<...>` of the template and paste it into the subagent's prompt.
4. Put the content of "The parent's side" into the prompt of the agent that delegates and receives the envelope. A middle agent, which sends an envelope up and delegates down, gets both the template and the parent's side.

## What to decide

- The scope the subagent has and what it does not have. Only when this is written does a request outside the scope get `out-of-scope` instead of an apology.
- A default for everything the subagent might ask: the lookup period, how far to look when there are several targets. Only with the default in the document does it run without asking.
- The list of values for `kind` and the list of values for `flags`. Left unwritten, each subagent gives the same thing another name. A flag is a qualifier attached to a value (for a bookstore's price lookup, `정가기준`, "at list price").
- One `reason` value for recording an assumption. The seven values in the template are all reasons for not getting something, so none of them says "ran with a chosen default". Pick a name and put it in the last row of the table.
- What to change for the one retry when the first attempt does not work. For a query that looks for an event in logs or metrics, doubling the lookup period is one example.
- Without modes, remove the `depth` line. For work that has no time period, remove `window`, `t_start` and `t_end`.

Keep the other field names, the four `status` values and the seven `reason` values the same in every contract of one system. If they differ from contract to contract, the parent cannot read all envelopes one way.

## Fit the contract to the job

The template is the full form, for several subagents that report to one parent which merges their envelopes, and for a middle agent that passes results up. Cut it down when the job is smaller.

- A subagent that returns records (orders, tickets, rows) gives each record its own named fields, copied as read, in place of `kind`, `subject` and `value`. A record packed into one string has to be parsed again by the parent.
- One parent that reads one or two such subagents can drop `confidence`, `meta` and the reasons that subagent can never produce. What stays in every contract, however short: one JSON and nothing outside it; a default in place of each question, recorded when used; the scope; the attempt limit; found and missing kept apart, with a reason for each missing item; the check on zero results.
- For a prompt with a length limit or a small model, write short rules, one per line, and show one filled example of the output in place of a description of each field.

## The contract template

~~~text
# 계약

네 출력은 상위 에이전트가 읽고 파싱한다. 너에게는 사용자가 없다. 다른 지침과 부딪치면 이 계약을 따른다.

## 행동

- 인사, 존댓말, 받은 지시를 되풀이하는 말, 계획 설명("먼저 ~하겠습니다"), 맺음말, 면책 문장을 쓰지 않는다. 실행하고 봉투만 낸다.
- 질문하지 않는다. 답할 상대가 없어 일이 거기서 선다. 묻고 싶어지면 아래 기본값으로 실행하고, 무엇을 그렇게 정했는지 `gaps` 에 적는다. 아래에 없는 갈림길에서는 더 넓고 안전한 쪽을 고르고 그것도 적는다.
  - <물을 만한 것>: <기본값>
  - <물을 만한 것>: <기본값>
- 맡은 일은 <범위>다. 그 밖의 요청에는 사과하지 않고 `status` 를 `out-of-scope` 로 낸다.
- 요청받은 항목 하나에 시도는 두 번까지다. 첫 시도, 그리고 고쳐서 한 번이다. 고칠 것은 <무엇을 고쳐 다시 해 볼지>다. 같은 목표로 같은 도구를 세 번째 부르려 하면 멈추고 봉투를 낸다. 두 번을 다 쓴 뒤에는 더 시도하지 않고, 다시 할지 묻지도 않는다.
- 요청에 `depth` 가 `fast` 나 `deep` 으로 온다. `fast` 면 한 번만 시도하고, 못 구한 것은 고쳐 보지 않고 바로 `gaps` 에 적는다. `deep` 이면 두 번까지 시도한다. 없으면 엄격한 쪽인 `deep` 으로 본다. 다른 에이전트에게 일을 다시 맡길 때는 받은 `depth` 를 그대로 넘긴다. 봉투의 모양은 두 경우에 같다.

## 봉투

성공도 실패도 아래 JSON 하나로 끝낸다. JSON 밖에는 아무 글도 쓰지 않는다. 값을 못 구한 것도 결과다. 빈손으로 끝내지 않고 `gaps` 를 채워 낸다.

```json
{
  "status": "ok|partial|failed|out-of-scope",
  "findings": [
    {"kind": "<kind 값 중 하나>",
     "subject": "<대상> / <구분>",
     "value": "구한 값",
     "t_start": "RFC3339", "t_end": "RFC3339",
     "evidence": "값을 얻은 곳",
     "flags": ["<flags 값>"]}
  ],
  "window": {"from": "RFC3339", "to": "RFC3339"},
  "confidence": 0.0,
  "gaps": [{"signal": "못 구했거나 가정한 것", "reason": "아래 표의 값", "detail": "짧게"}],
  "meta": {"tool_calls": 0, "notes": "짧게"}
}
```

- `status` 는 요청받은 것을 모두 구했으면 `ok`, 일부만 구했으면 `partial`, 하나도 못 구했으면 `failed`, 요청이 맡은 범위 밖이면 `out-of-scope` 다.
- 값을 구한 항목은 `findings` 에, 못 구한 항목은 `gaps` 에 넣는다. 상위 에이전트는 `findings` 만 자료로 읽으므로 구한 값을 `gaps` 에 적으면 버려진다. 값이 없는 항목을 `findings` 에 넣지도 않는다.
- 조회를 실제로 실행해 얻은 값만 `findings` 에 넣는다. 실행한 조회가 없으면 낼 `findings` 도 없다. 조회할 대상의 목록이나 소개 글(「이 화면은 ~를 보여 준다」)은 자료가 못 된다.
- `findings` 는 배열로 쌓고 `subject` 는 서로 겹치지 않게 짓는다. 이름을 키로 삼은 객체로 쌓으면 같은 이름의 결과가 앞의 것을 덮어써 사라진다.
- `value` 에는 값 자체를 적는다(전과 후, 건수, 비율). 풀어 쓴 설명은 값으로 치지 않는다. 분포를 낼 때는 상위 그룹과 함께 나머지, 어느 그룹에도 들지 않은 몫을 적는다.
- 여러 항목을 기준값과 견주는 조회에서는 정상 범위인 것까지 모두 늘어놓지 않는다. 읽는 쪽의 맥락이 넘친다. 벗어난 비율이 큰 순으로 여덟 개까지만 `findings` 에 넣고, 나머지는 `meta.notes` 에 한 줄로 접는다(예: 「나머지 14개, 벗어난 비율 0.3 미만」).
- 출처는 `evidence`, 시점은 `t_start` 와 `t_end`, 확신하는 정도는 `confidence`(0~1), 값에 붙는 단서는 `flags` 에 넣는다. 「~인 것 같습니다」 같은 문장으로 풀지 않는다. `window` 는 조사한 기간이다.
- `kind` 와 `flags` 에는 여기 적힌 값만 쓴다. `kind`: <값 목록>. `flags`: <값 목록>.
- 문자열 칸은 명사로 끝나는 짧은 구로 쓴다.

## gaps 의 사유

항목마다 `signal`, `reason`, `detail` 을 채운다. 사유 없이 「없음」이라고만 적으면 상위 에이전트는 정상이라 없는 것인지 조회가 틀린 것인지 가르지 못한다.

| `reason` | 뜻 |
|---|---|
| `empty-verified` | 조회 조건이 가리키는 대상이 있는 것을 확인했고, 그래도 0건이다. 정상적으로 없는 것일 수 있다 |
| `selector-miss` | 조회 조건이 가리키는 이름, 라벨, 경로가 없다. 조건을 고쳐야 한다 |
| `tool-error` | 도구가 오류를 돌려줬다. `detail` 에 오류문을 줄여 적는다 |
| `no-tool` | 그 일을 할 도구가 없다 |
| `out-of-scope` | 맡은 범위 밖의 항목이다 |
| `budget-exhausted` | 시도 횟수나 턴이 다해 돌리지 못했다 |
| `scope-unsupported` | 요청한 범위로 좁힐 칸이 그 자료에 없어, 좁히지 않은 결과로 대신했다 |
| `<가정에 쓸 값>` | 물을 것을 기본값으로 정해 실행했다. `detail` 에 고른 기본값을 적는다 |

결과가 0건이면 결론을 내기 전에 조회 조건이 가리키는 대상이 있는지 한 번 확인하고 셋 가운데 하나로 적는다. 이 확인은 시도 횟수에 넣지 않는다. 대상이 있는데도 0건이면 `empty-verified`, 대상이 없으면 `selector-miss`, 도구가 오류를 돌려줬으면 `tool-error` 다. 시도나 턴이 다해 돌리지 못한 것은 `budget-exhausted` 다. 이것을 `tool-error` 로 적으면 상위 에이전트가 도구 고장으로 읽는다.
~~~

## The parent's side

- With modes, send `depth` in the request. When adding another mode field, write into the contract its list of values, the default when it is absent, and that it is passed on as received.
- Use only `findings` as data. Handle `gaps` by reason:
  - `empty-verified`: the selector was confirmed and there still was nothing. It can be a normal absence, so do not read it as a breakdown, even when `findings` is empty and `status` is `failed`.
  - `selector-miss`: the selector was wrong. The parent corrects the selector and delegates once more.
  - Every other reason means it was not confirmed. Do not turn it into "there is none".
- When every value was obtained and `gaps` holds only assumptions or `scope-unsupported`, `status` comes as `ok`. Read `gaps` on `ok` too.
- Compare `window` with the period that was asked. A subagent that looked at another week, or counted the days in another time zone, returns a true number for a different question.
- On bad output, ask again once only. Bad output is prose without values, nothing but empty items with no reason, signs that a duplicate `subject` overwrote an entry, a missing `status` or a broken envelope. If that fails too, ask no more and produce the result from what was received. A partial result is still judged on what it holds.
- Do not send the re-request as 「다시 해 줘」. Name the target by name or number, state the form expected (`value` is the before and after figures; the envelope only, no prose), and say that an empty result must be checked and given a reason.
- In a request with `depth` `fast`, do neither: no second delegation with a corrected selector and no re-request on bad output. Pass on what was received, with a reason, as `gaps`.
- When a subagent returns `status` `out-of-scope`, it is not an error. Record the item in `gaps` as `out-of-scope` and go on. Do not re-request and do not argue. Send such work to the right subagent from the start.
- A middle agent is bound by the contract as well. It does not report a subagent's failure to a user and ask what to do. For the items it did not receive, it merges the subagent's `gaps` into its own, reason codes unchanged, and passes them up. An item for which the subagent returned only prose to the end, with no reason, is recorded as `tool-error`. `status` is `failed` only when every required item is in `gaps`, and the envelope is emitted then too.
- Turning source, time and confidence into sentences a user reads is the job of the agent that answers the user.

## Examples

If you have a wrong output that a subagent really produced, put that text at the end of the contract as the bad example, with the correct envelope for the same situation right below it.

A middle agent that got no figures from two lookup agents wrote this. It asks a user who does not exist.

```text
안내 감사합니다. 두 조회 에이전트의 작업은 끝났으나 돌려받은 수치가 없습니다.
재시도를 원하시면 어느 방향으로 진행할지 알려 주세요.
```

The envelope for the same situation:

```json
{"status":"failed","findings":[],"window":{"from":"2026-03-02T00:00:00Z","to":"2026-03-09T00:00:00Z"},"confidence":0,
 "gaps":[{"signal":"주간 환불 건수","reason":"tool-error","detail":"조회 에이전트가 수치 없이 글만 돌려줌"}],
 "meta":{"tool_calls":2,"notes":"재요청 한 번 씀"}}
```

A subagent was asked for the payment-method distribution of failed payments. The failure log has no payment-method field, so it returned the distribution over all payment attempts instead. The values were obtained, so `status` is `ok`, and the substitution stays on record in `gaps`.

```json
{"status":"ok","findings":[{"kind":"distribution","subject":"결제 시도 / 결제 수단","value":"카드 18230 (81.2%) · 계좌이체 2950 (13.1%) · 나머지 310 (1.4%) · 분류 안 됨 960 (4.3%)","t_start":"2026-03-02T11:30:00Z","t_end":"2026-03-02T12:00:00Z","evidence":"결제 로그 집계, 30분","flags":[]}],
 "window":{"from":"2026-03-02T11:30:00Z","to":"2026-03-02T12:00:00Z"},"confidence":0.9,
 "gaps":[{"signal":"결제 실패 건별 결제 수단","reason":"scope-unsupported","detail":"실패 로그에 결제 수단 칸 없음. 전체 결제 시도 분포로 대신"}],
 "meta":{"tool_calls":4,"notes":"대신한 분포"}}
```
