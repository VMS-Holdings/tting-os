# Reading 1: what should be there and is not

## Fix before looking

### What has to be filled in

If the document states its own question (a Key Question), that question is the checklist, and check 1 below compares the document against it. If there is no such question, replace check 1 with this table: for each kind of statement, see whether these items are there. Checks 2 to 9 run in both cases.

| Kind of statement | Items that should be there |
|---|---|
| Policy, rule | who it covers, conditions, procedure, result, how it is undone, exceptions |
| Product, feature | what it is, for whom, price and billing, how it is offered and shown, why people use it, scope (region, audience) |
| Event (acquisition, launch, partnership, change) | when, who, why, how, result, scope |
| Revenue structure | the revenue items listed below |

### Two closed lists

Check 4 (pairs) and check 7 (revenue items) ask only about what is on a list. Fix both lists before looking for findings, and add nothing to them during the reading. These lists are the one place where knowledge from outside the document is used, and adding items that come to mind while reading ends in invented industry conventions.

- Revenue items. State in one line what type of business the document covers, and write down the revenue items of that type. Do not make the list longer than the one below. For a business that connects a selling side and a buying side (platform, marketplace), use the list below as it is.
  - 「입점비와 등록비」 (seller entry and listing fees) / 「거래 수수료」 (transaction commission) / 「광고」 (advertising) / 「구독과 멤버십」 (subscription and membership) / 「결제와 정산 수수료」 (payment and settlement fees) / 「배송과 물류」 (delivery and logistics) / 「부가 서비스(검수, 보증, 보험)」 (add-on services: inspection, warranty, insurance) / 「데이터와 API」 (data and API) / 「금융(대출, 선정산)」 (finance: loans, advance settlement)
- Pairs. 「제재와 해제·복구」 (sanction and lifting or restoration) / 「차감과 회복」 (deduction and recovery) / 「승급과 강등·소멸」 (promotion and demotion or expiry) / 「가입과 탈퇴」 (joining and leaving) / 「인상과 인하」 (raise and cut) / 「진입과 철수」 (entry and withdrawal)
  - If the business in the document clearly has a two-way rule that this list does not cover, add that pair at this point.

## When to ask

In all nine checks (the table included, when it replaces check 1), ask only when the subject (the rule, product, event, term or claim you would ask about) is central: it appears in the document title, a section title or a summary sentence. A claim (check 6) is also central when it is the document's conclusion. Checking every sentence of the body and flagging everything makes noise that buries what matters.

## The nine checks

1. `unanswered_kq` The question the document set for itself has no answer.
   - Where items repeat (per company, per case), compare each one against the question.
   - Flag a place that lists facts but does not answer the question. It is not a blank cell under check 9: it goes to `[채워야 할 것]`.
2. `undefined_item` A name appears, but what it stands for does not.
   - Cost or revenue item: ask what it is when it is among the top five by share.
   - Term: ask when it recurs or is an axis of the document. In a business document, ask as far as how it makes money.
   - Foreign word or trade jargon: ask even after a single appearance when it is used, undefined, as material for a claim.
   - Event: ask when another sentence points to it as a cause or a premise (「~ 이슈 이후」 "after the ~ issue", 「~ 사태로」 "because of the ~ incident").
   - Actor: ask who it is when a person or company that carries the weight of a claim or a mechanism is only named.
   - Item that is a link with no content: `[채워야 할 것]` when it serves as evidence for a claim (a title copied over alone is a sign the link was never opened), `[다듬을 것]` when it is one of a list of reference materials.
   - A link does not replace an explanation. If the link is not that explanation, treat the item as empty.
3. `missing_mechanism` A central event or structure has no "how".
   - Look for a result with no method ("acquired a 60% stake", with no word on whether the shares were existing or newly issued, or how the money was raised).
   - When a way of trading or fulfilling is presented as the feature that defines the business (parcel shipping, own delivery, escrow payment), open three slots: who performs it (in-house, outside contractor) / who pays the cost / how much the operator keeps.
   - When the billing structure leaves the paying side with almost no risk, ask for the allocation rule if the document has none. Demand overflows under such billing, so there is normally a rule that decides who gets served first.
4. `missing_counterpart` A two-way rule on the pair list has only one direction written.
5. `missing_baseline` A change is claimed without its starting point.
   - A statement of change (「~로 확장」 "expanded into ~", 「~에 집중하는 흐름」 "a shift toward focusing on ~", 「~로 전환」 "switched to ~") needs two terms, before and after. Flag it when only the after is there.
6. `abstract_claim` A claim stops at the abstract level, with no evidence one level down.
   - Test: if the sentence still makes sense with another company's name swapped in, it is not concrete yet (「충성 고객층을 키웠다」 "grew a loyal customer base", 「시너지를 창출했다」 "created synergy", 「종합 플랫폼으로 고도화했다」 "advanced into a comprehensive platform").
   - Depending on the kind of claim, it should come down to one of these four. If none is there, say which one is missing.
     - Target: the name of who or what (which segment 「틈새 고객층」 "niche customers" is, which group 「사람들」 "people" are).
     - Path: the screen-by-screen order a user goes through (which order of discovery, click and purchase 「연결했다」 "connected" or 「시너지를 냈다」 "produced synergy" stands for).
     - Incentive: what was given so that people did it (whether 「~할 수 있는 구조를 만들었다」 "built a structure where ~ is possible" means a new field, a popup or a reward).
     - Raw material: a few real cases (captured posts or real screens behind 「이런 경향이 있다」 "there is such a tendency").
   - In a benchmarking document, the default level to come down to is the path. Scale figures (number of members, number of sellers) cannot be copied; a path can.
7. `missing_revenue_item` The revenue structure is listed, and an item on the revenue list is not even mentioned.
   - Flag only an item that could plausibly exist, given the revenue sources and the business description already in the document. Do not ask a service with no physical shipping about delivery and logistics, or a non-financial business about loans.
   - Do not walk the list from top to bottom demanding "write 'none' where there is none".
8. `missing_conclusion` No one-line conclusion can be drawn from the document as a whole.
   - Where in the document the conclusion sits does not matter. If there is none, say what else is needed to get to one.
9. `gap` The same item structure repeats three times or more, and some cells are empty or noticeably shallow.
   - Here the subject is the repeated item (a section per company, a row per case). Ask for a cell only when the document's question or conclusion needs its topic. A detail that only one item carries and the question does not need is not a blank in the others.
   - Default layer: `[다듬을 것]`.
   - `[채워야 할 것]` when that axis is the core topic of the document (the cancellation-reason cell in a document that studies why people cancel) or when another sentence takes the blank as its premise.
