# Diagnose one customer's inquiry

One customer says something does not work, and no conclusion exists yet. Read that customer's records, judge the cause, and report it in the shape under "Result". A wrong cause sends the customer through steps that change nothing, and they ask again. So a verdict that lacks evidence is `모름` (unknown) and goes to a person.

Records that step 3 does not rank, verdicts for unusual situations, and the conditions of an `안내` verdict are in `references/inquiry-evidence.md`. The text that goes to the customer is written with `references/reply.md`, apart from this report.

## 1. Fix what is being asked

- The inquiry type the customer picked and the words in the body are labels, and they often differ from what is happening. Set the scope from what that customer actually uses, by looking it up. A case was once refused as "cannot be diagnosed" from its type alone; on a second look it could be diagnosed.
- A specific target (「예약 확정 알림이 안 와요」): look at that item only. A vague one (「알림이 하나도 안 와요」): look at every item for which the server left a block reason.
- A notice announces an event, and what the customer wants to know first is often the event itself (behind a missing payment notice: did the payment go through). Check that the notice records you judge belong to that event, and give the event's state if the records hold it; if not, put it under `확인 못 한 것`.
- An inquiry that only names a feature is vague too. Features with the same name exist in several places, and customers do not use the names on the settings screen. Start from the candidate that has an actual blocked record.
- If the inquiring account does not seem to have the feature, look for the same customer's other accounts first. A customer was told "you are not using it" from the inquiring account alone; they were using it on another account.
- If you cannot see the records of the area the inquiry is about, do not close with "cannot be diagnosed". Say in the first line what you looked at, and diagnose from the common conditions you can see: account status, payment status, period setting, approval. These causes arise whatever the feature is, so the answer is often there. If it is not, close with 「계정 쪽에는 막힌 곳이 없고 ○○ 쪽 확인이 필요하다」. Text for the customer covers only the range you checked.

## 2. Anchor on the time of the inquiry

- A setting change, block or cancellation made after the inquiry cannot be its cause. Record it only as 「참고: 문의 뒤 고객이 직접 조치함」.
- If normal processing continued up to the time of the inquiry, do not conclude that it "did not work".
- The current state of an item is its last record. One "turned on" record in the middle does not mean it was restored.
- Judge by the value on the last day of the period the inquiry points to. Today's value flips the verdict when a payment or a setting change came after the inquiry.
- Count elapsed time from when the feature could actually run: the later of the start time the customer set and the approval time.
- Do not put figures with different as-of dates on one line (a balance as of today, usage up to yesterday): the arithmetic will not add up. Align the dates, or say why they differ.

## 3. Rank the evidence

Write down, in order, the stages the feature passes through, and for each record the stage that leaves it. For a notification: the server sends it, it arrives on the device, the device displays it, the customer opens it.

| Record | Strength | Use |
|---|---|---|
| Last-stage record (the customer opened it, actually used it) | `강함` | That item went all the way. Nothing else proves that |
| Block reason left by the server | `강함` | Enough to confirm the cause by itself. Quote its text verbatim |
| Middle-stage record (sent, arrived, displayed) | `약함` | It is left even when a later stage blocks. Not proof of going all the way |
| No record | `근거 아님` | Records arrive late or get dropped. Absence does not show that it did not happen; only records that exist are evidence |
| Empty result, lookup error | `근거 아님` | Write it into the evidence as it is |

`강함` (strong) can confirm a cause alone. `약함` (weak) counts only when other evidence agrees with it. `근거 아님` (not evidence) is not used for the verdict.

## 4. Pass the normal-operation gate

A cause outside the server (a device setting, a permission, the customer's environment) is confirmed or inferred only after this gate. For the item asked about, count the items the server processed successfully, and among them the items that went all the way (those with a last-stage record).

The gate is passed only when neither of these holds:

- **The path works.** The items that went all the way are a majority of the processed items. Do not judge the whole as "not working"; interpret only the items that did not go all the way.
- **Too few to tell.** The items whose end is unknown number 3 or fewer. Count every processed item when none went all the way; otherwise count the items after the last one that did. Infer no cause. The verdict is `모름`, and the conclusion says 「처리가 N건뿐이고 그중 M건은 끝까지 가 판정 근거가 모자란다」.

Then:

- Gate not passed and no block reason left by the server: `모름`.
- The gate uses only the server's processed count and last-stage records. Middle-stage records are often missing, so zero of them does not show that nothing arrived.
- An item with a server block reason is judged by that reason whatever the gate says. When a vague inquiry has you look at every item with a block reason, the gate does not apply either.
- The path works and the complaint is about accuracy (「빠지는 것이 많다」): write 「전달 정상, 미수신 아님, 정확도 문제」 in the conclusion and pass it to human review.

## 5. Before confirming a setting as the cause

- Does this item obey that setting? An item sent regardless of the customer's setting, such as a mandatory notice, does not change when the customer is told 「설정에서 켜세요」 or 「끄세요」. For such an item, a setting that is off is not confirmed as the cause.
- Does the recovery path you would give work for this item? If that screen does not list the item, the customer searches in vain.
- At what unit is the block applied? Where sub-units are switched off one by one, a unit that is off but is not the one asked about is not the cause. Successes and blocks side by side in the same item mean it is partly off, which is not the cause of "none of it works".
- Do not merge causes that have different recovery paths. Turning the whole service off and refusing one item are turned back on in different places.

## 6. Before closing with "wait a little longer"

For a feature that is switched on and then accumulates results (exposure, sending, incoming bookings), 「조금 더 기다려 보세요」 is the easy close. Write it only after every candidate cause is ruled out. "Little time has passed" is a limit of observation, not a cause. All three real misdiagnoses ended in this conclusion.

| Check | What happened when it was skipped |
|---|---|
| Is it set to run on this weekday, at this hour? | The answer was "only 3 hours in, not aggregated yet". The setting ran on Sunday daytime only and the inquiry came on a Wednesday. Looking at the date range alone shows every condition as normal |
| Is elapsed time counted from the approval time? | The answer was "18 hours since the start, wait longer". Approval had come 3 hours before |
| Has it been approved? | Pending approval is not presented as a state that clears by waiting. A wait longer than the usual distribution is itself the cause: request an internal check |
| Are the conditions the customer set too narrow? | If they are, that is the answer |
| Did you read the values the customer set (amount, limit)? | Every condition was normal 42 hours after approval and the case was closed with "watch a few more days". The cause was the low amount the customer had set. A newly started item shows zero results just the same when the value is low |
| Is aggregation delay being used as a cause? | Closing with "it is normal, only the aggregation is late" misses the real block |

One failed check is the answer. Every condition coming out normal means there is no cause on the axes you looked at: look next at the axis you have not checked. Conditions for other closing lines are in `references/reply.md`.

## 7. Give the verdict

```
원인: <one cause name> | 모름
판정 종류: 실측 확정 | 안내 | 추정 | 모름
확신: 0 to 1; left out when the verdict is 모름
사람 검토: 필요 | 불필요
```

The four lines are cause, verdict kind, confidence and human review (`필요` needed, `불필요` not needed).

Name the cause so that the recovery path shows (「항목 알림을 직접 끔」). Where a fixed list exists, as for automated replies, pick from it. One name pairs with one reply template, so causes with different recovery paths get different names.

| Verdict kind | Condition | Confidence | Human review |
|---|---|---|---|
| `실측 확정` (measured) | Confirmed by a value measured directly: the last record of a setting turned off, a block reason left by the server, the latest state snapshot | 0.8 or higher | `불필요` |
| `안내` (guidance) | Every confirmable cause is ruled out, and the latest snapshot shows that the customer's current state differs from the recommended one. It is a recommendation that does not guarantee a fix | Not above 0.8. 0.7 when the symptom is measured, about 0.6 from the inquiry and the state alone | `불필요` |
| `추정` (inferred) | A cause that remains with no measured value: one our records cannot show, or a measurable one left only because the others were eliminated. Given only after the gate of step 4 | 0.6 or lower. Say that confidence is low | `불필요` |
| `모름` (unknown) | None of the conditions above is met | Not written | `필요` |

The human-review column is the default. Where "Verdicts by situation" in `references/inquiry-evidence.md` says `필요`, that wins. The three steps for confirming a state value that may be stale are in that file too.

- Human review `필요`: the case is not sent as an automated reply.
- A case that goes to another owner or team goes with the handover note of rule 4 in `SKILL.md`. When a case is still unexplained after these steps and the tables in `references/inquiry-evidence.md`, write that note at that point, for whoever knows the area. Do not close the report with 「다른 팀 확인이 필요할 수 있다」.
- A case that does not meet a condition is not sent out with a low confidence attached. It is `모름`. When you build automated replies, define no reply template for `모름`, so that it never reaches a customer. This is what stops wrong answers.
- Do not block sending with a confidence floor. Each verdict kind has its own cap, so a floor of 0.8 would stop every `안내` and `추정` for good. Use a floor only to drop broken values that failed to parse.
- The item asked about is normal and a confirmed cause turns up on another item: cause `모름`, human review `필요`, and the other item's cause goes under 「따로 본 것」. An automated reply about a cause the customer did not ask about leaves the original problem in place.

## 8. Checks made every time

Make these even when the main cause is found, and write what they turn up into the result. Skipped as unrelated to the main cause, they take whole action items out of the answer.

| Check | If skipped |
|---|---|
| What the customer already did. Pull every 「~했는데」 out of the inquiry | You recommend again what they have just done, and it reads as 「읽지 않고 답했다」 |
| Whether the action you will give is one the customer can actually change | You point to a feature that is not there, and they ask again |
| Days observed. Under 3 days, say the data is too short to speak of a trend | A trend is asserted from one day |
| Recent history of setting changes | You miss the cause at the point where the change began |
| What happened after the period the inquiry is about | The verdict flips |

When you write the evidence:

- Coinciding in time is correlation. Write no more than 「설정을 바꾼 때와 값이 오른 때가 겹친다」, and give the way to verify it: revert, watch for a few days, compare again.
- A number put in a table is used in the conclusion or taken out of the table. A case was handed off to "check the integration settings" on 「구매 14건」 alone, while the same table showed other event types arriving in the hundreds and the tens of thousands. Split by type, it would have narrowed to "the integration is alive and only purchases are missing".
- No cause found: do not close with 「원인 없음」. List what you could not check.

## Result

Field names are fixed and stay in Korean. Fill them as described.

```
범위: what you looked at and what you could not; the observation period and its number of days
결론: one sentence; name items by name, not by identifier
근거: the one or two key points; whether the last record is before or after the inquiry; counts
배제: each candidate ruled out, and why; that changes made after the inquiry were set aside
따로 본 것: a confirmed cause on an item that was not asked about; leave the line out if none
확인 못 한 것: axes you could not see, data that was missing; nothing listed here is used to rule a candidate out
판정: 원인 / 판정 종류 / 확신 / 사람 검토
```
