# Where meaning shifts: each edited sentence next to its original

Open this when judging a line the script reported, when comparing edited sentences by eye after a clean run, and when the script cannot be run.

## Eight things to compare

Put every edited sentence next to its original sentence and check that the following are unchanged. The last column says how far `scripts/fidelity_check.py` reports the item.

| Compare | How it shifts | Script |
|---|---|---|
| Strength | 「~한다」 and 「~할 수 있다」 swapped: certain and possible change places. 「보장하지 않는다」 shortened to 「넘지 않는다」: a guarantee appears that was not given | Reports only when the count of qualifiers changes |
| Scope of a negation | 「측정한 결과는 아니다」 turned into 「측정에 근거하지 않았다」: an assertion about the grounds is added | Counts negations only. It cannot see their scope |
| Condition | The 「만」 of 「~한 경우에만」 is lost, or a condition where both have to hold, or an exception | Counts words such as `~만`, `모두`, `제외`, `다만` |
| Quantity and unit | A number of times, a period or a count changes, or its unit. Business days and calendar days are different units | Sees Arabic numerals and units. It cannot see numbers written in Hangul (`두 번`, `세 배`) |
| Cause | Two facts that stood side by side get tied by 「때문에」, 「그래서」, 「~하려고」 | Reports only when the count of causal expressions changes |
| Connection | A sentence is split in two and the condition or contrast between the halves is cut. Show the relation again with a word such as 「다만」 or 「그래서」 | Cannot see it |
| Name | A direct quotation, a proper noun or a code name changes | Looks only inside quotation marks and code spans |
| Dropped fact | A sentence is deleted whole and a fact only it held disappears | Reports only facts that carry a number, a quotation or a qualifier |

## Pairs that do not mean the same

Editing a sentence easily swaps obligation, estimate, limit and condition. The right-hand sentence looks smoother and does not say the same as the left.

| Original | Wrong edit | What changed |
|---|---|---|
| 「신분증 사본을 내야 환불이 접수된다」 | 「신분증 사본을 내 주세요」 | A condition became a request. What happens without the copy is gone |
| 「이 오류는 다시 나타나지 않을 수 있다」 | 「이 오류는 다시 나타나지 않는다」 | A possibility became an assertion |
| 「결제 수단을 등록한 경우에만 쿠폰이 보인다」 | 「결제 수단을 등록하면 쿠폰이 보인다」 | A necessary condition reads as a sufficient one |
| 「배송은 대개 이틀 안에 끝난다」 | 「배송은 이틀 안에 끝난다」 | A sentence that allowed exceptions became a guarantee |
| 「측정한 결과는 아니다」 | 「측정에 근거하지 않았다」 | A statement of fact became a ruling on the grounds |
| 「여권과 비자가 모두 필요하다」 | 「여권과 비자가 필요하다」 | That both are needed is blurred |
| 「환불 여부를 확인하는 중이다」 | 「환불 여부를 확인했다」 | Work in progress became finished work |

## How far "done" goes

Do not replace the level the original states with a word of a higher level. The script reports it only when a qualifier or a negation came or went with the word. 「구현했다」 changed to 「동작한다」, or 「실행해 봤다」 to 「검증했다」, passes without a line.

| The original says | Raised to |
|---|---|
| `계획했다` (planned) | `구현했다` (implemented) |
| `구현했다` (implemented) | `동작한다` (it works) |
| `실행해 봤다` (ran it) | `검증했다` (verified) |
| `테스트를 돌렸다` (ran the tests) | `문제가 없다` (no problem) |
| `한 기기에서 확인했다` (checked on one device) | `모든 기기에서 동작한다` (works on every device) |
| `원인으로 추정한다` (estimated as the cause) | `원인이다` (is the cause) |

When the original does not tell the level, do not raise it. Leave 「확인하지 않았다」 or a question.

## Edits that touch strength

- Stacked hedges (「~할 가능성이 있을 수 있다」, 「가능성을 배제할 수 없다」): keep exactly one hedge (「~할 수도 있다」). With all of them gone the sentence is an assertion.
- A double negative (「불가능하지 않다」) becomes 「~할 수 있다」 or 「~할 수도 있다」, whichever matches the original strength.
- When endings on a guess are crowded and you reduce them, change the form only. Do not turn a guess into an assertion.
- When a number is shortened to make it easier to read (「4,812건 가운데 401건」 to 「열두 건에 한 건꼴」), at least one figure of the original stays. The script reports the shortened one as `빠짐`; list it under `의도한 변경`. A specification value that is implemented as written is not shortened.

## Qualifiers the script counts

Words with the same meaning are counted under one name, so 「대개」 changed to 「보통」 is not reported. A word that is not in this list is not counted: look for it yourself.

- Rough amounts: `약`, `대략`, `정도`, `가량`, `쯤`, `안팎`, `거의`, `남짓`
- Range and limit: `최대`, `최소`, `적어도`, `이상`, `이하`, `미만`, `초과`, `이내`
- Amount and frequency: `일부`, `대부분`, `대개`, `모두`, `전체`, `항상`, `가끔`, `자주`, `드물게`
- Condition: `~만`, `뿐`, `한해`, `제외`, `다만`, `예외`
- Possibility and estimate: `~ㄹ 수 있다`, `~것 같다`, `~로 보인다`, `추정`, `예상`, `아마`, `가능성`
- Whether something is finished: `아직`, `~하는 중` (in the form `확인 중`, `진행 중`; 「확인하는 중」 is not counted), `잠정`, `예정`
- Obligation: `~야 한다`, `필수` and words like it
