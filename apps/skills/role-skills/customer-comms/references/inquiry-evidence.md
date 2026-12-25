# Inquiry evidence and verdict tables

Read this together with `references/inquiry.md`. The verdict kinds and their conditions are in step 7 of that file. The examples here are notifications and settings that are switched on and then waited on. For another feature, read the stage and record names as that feature's.

## More records and their strength

| Record | Strength | Use |
|---|---|---|
| Last record in the history of setting changes | `강함` | A candidate cause only when it is earlier than the inquiry |
| Latest state snapshot | `강함` | The only way to know the current state. Without a snapshot the state is unknown |
| A snapshot value known to stay stale (a 「차단됨」 flag reported by the device) | `약함` | Not confirmed from this alone. Take it through the three steps under "State values that may be stale" |
| A setting still at its default | `약함` | Not a cause while processing is normal |
| An aggregate table built from a sample | `약함` | No basis for counts or rates; measure again on a table that counts everything. A sampled table gave "views are up and only the response rate halved"; the exact count showed both down by a little over 20% |
| A short sample handed over by another tool | `약함` | Not passed on as the overall trend |
| A record this path or device never leaves, missing | `근거 아님` | First find out which record is left on which path, and when it is uploaded. Some are held on the device and uploaded the next time the app is opened |
| A past refusal | `근거 아님` | The customer may have turned it back on since. The current state comes from the latest snapshot only |
| A record that holds only the items that passed | `근거 아님` | It can say neither 「이 값이면 충분하다」 nor 「이 값이 문제다」. Without the customer's own result records, give no verdict and ask whoever knows that area. Until the answer comes, write neither 「값 문제는 아니다」 nor 「기다려 보세요」 |
| Today's data not in yet | `근거 아님` | A limit of observation. Not a cause |

"It cannot be checked" is a claim as well. From an aggregate table alone the answer was 「시간대별로는 확인할 수 없다」; a more detailed record held all of it. Look for a more detailed record before writing that.

## State values that may be stale

A value such as a device-reported 「차단됨」 is confirmed as the cause only after all three steps, in this order.

1. **Match.** The item asked about is the item the value points to.
2. **Time.** Failing to go all the way continues after the moment it appears to have been blocked. A single record that went all the way does not rule the value out.
   - No record went all the way: this points to a block. Go to step 3.
   - Dozens of items or more were processed after the last one that went all the way, and none of them did: treat it as blocked from that point. The records before it are history from before the block and do not rule it out.
   - Items kept going all the way until recently, or nothing was processed after the last one that did: the value is not the cause. Treat it as stale, and rule it out or defer the judgement.
3. **Sample.** Confirm only when the items whose end is unknown number in the hundreds or more, counted as in step 4 of `inquiry.md`. Under 100, lower the confidence and ask for human review. Name the blocked item.

## Verdicts by situation

Only situations that `inquiry.md` does not cover.

| Situation | Verdict |
|---|---|
| The block reason applies only in certain hours, and the last record of the customer's setting is off as well | The customer's setting is the cause. A time-window block is merely recorded first during those hours, so that reason alone does not confirm it |
| The complaint is 「계속 와요」 about an item that is sent regardless of the customer's setting | The customer has no way to turn it off. `모름`, human review `필요` |
| The server processed it successfully, it did not arrive or arrived very late, and a restricted state of the device is measured | `실측 확정` |
| The same, but the restricted state is not measured and it remains only by elimination | `추정`, confidence 0.6 or lower |
| Every confirmable cause is ruled out, and the latest snapshot shows a setting that differs from the recommended one | `안내` |
| The same, but there is no state snapshot | `모름` |
| Every confirmable cause is ruled out, and the candidate left cannot be seen in our records | `추정`, confidence 0.6 or lower. `모름` if the normal-operation gate was not passed |
| It arrived, but with no sound or pop-up, so it went unnoticed | Exclude it from "not received". Human review `필요` |
| A record shows that the server bundled or delayed it on purpose | That is the cause. It is not a problem with the customer's setting, so human review `필요` |
| The device registration value used for delivery became invalid and no re-registration is recorded after it | That is the cause. Human review `필요` |

## The `안내` verdict

`안내` recommends a change (「이렇게 바꾸면 나아질 수 있다」) without a confirmed cause.

- Confirm the customer's current state from the latest snapshot. A customer who is already on the recommended setting is not told to switch to it. With no snapshot the state is unknown and the exclusion of the other causes is unverified, so the verdict is `모름`.
- A measured symptom is not a condition. For some customers the records that measure the symptom are missing altogether, so requiring a measurement would leave exactly the customers who have the symptom without an answer. A symptom the customer reports plus normal server processing is enough. If something was measured, write it in the evidence.
