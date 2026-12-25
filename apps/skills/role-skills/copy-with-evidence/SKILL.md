---
name: copy-with-evidence
description: Writes candidates for short promotional copy (banner, push, event card), each with its level of evidence (measured, reported by operations, new hypothesis), checks first whether the copy is really the cause of a low click rate, leaves unknown values as placeholders, and keeps the copy true to the real offer. Use it for titles and descriptions of a benefit or event, for copy that does not get clicks, or before copy goes out. Not for metric interpretation, long articles or detail pages, or translating copy.
---

# Copy with evidence

For short promotional copy: a title and one or two lines of description that ask for a click (banner, push notification, event card). Rewrite live copy only after checking whether the copy is the cause, label every candidate with its level of evidence, and keep it inside the facts of the offer. This skill writes copy and does not publish it.

Write the output in the language of the request, Korean by default. Korean in backticks or `「 」` is a fixed label, a placeholder or example copy. Use labels and placeholders as written.

| Request | Path | Output |
|---|---|---|
| Fix copy that is already live (「잘 안 눌리는데 고쳐줘」) | Sections 1 and 2 first. Section 1 decides whether the copy is the cause; rewrites follow sections 3 to 5 | "Fixing live copy" |
| New candidates, next candidates after a past experiment, or a draft to check before it goes out (treat it as a candidate) | Sections 2 to 6 | "New copy" |

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- The files of this skill are for you to read. Do not tell the user to open them, and do not write as if they had them.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## Inputs

Get these before writing; ask when you can. What stays unanswered is written as unconfirmed, not guessed: under `미확인 조건` (unconfirmed conditions) in `전제` (premises), or as `확인 불가` (cannot be checked) in a diagnosis.

- Placement: surface, audience, character limits for title and description, the screen a click opens.
- Offer policy: the real end date; the amount, form and timing of what is given; the minimum condition; who is eligible; the condition for receiving it again.
- Social-proof numbers: source, counting period, region or scope, date of last update.
- Live copy only: the current copy, how many people actually saw it (viewers), how many clicked, days live, who it is shown to, the action it asks for.
- Past experiment and operations records, if any.

## 1. Is the copy the cause?

Answer these in order before rewriting live copy. Stop at the first step that fails. A cause outside the copy is still there after any number of rewrites.

| Step | Question | If it fails, do this first | `문제 유형` |
|---|---|---|---|
| 1 | Have enough people actually seen the copy to judge it? | Increase exposure | `노출` |
| 2 | Are the people who see it the people who can get the benefit? | Match who it is shown to | `대상` |
| 3 | Is the action it asks for structurally heavy? | Change the structure of the action | `행동 비용` |
| 4 | None of the three | Rewrite the copy | `문구` |

- Step 1 passes at 7 or more days live and 50,000 or more viewers: every day of the week is in, and chance moves the click rate little. Below that, do not call the copy good or bad, however high or low its click rate.
- Step 2 example: a coupon only e-book subscribers can use, shown to every visitor of a bookstore app, gets a low click rate whatever the copy says. Match the audience in the exposure settings. A qualifier in the copy such as 「구독자를 위한」 ("for subscribers") only stops everyone else from clicking.
- Step 3 fails for an action a person cannot finish alone and at once: writing a review, inviting someone.
- A step whose numbers were not given is `확인 불가`. Go on to the next step, which can still fail on what is known.

Outcome:

- A step failed: the type is that step's, and `권고` says what to fix outside the copy. Rewrites asked for are still given; say that they leave that cause in place, and which one to use until it is fixed.
- All three passed: the type is `문구`. Name what fails in the current copy (it does not show who does what, it does not say what the reader gets, the action and the reward are not connected), then give the rewrites.
- None failed but one or more are `확인 불가`: the type is `확인 불가`, and the copy is not stated to be the cause. Name under `권고` the numbers that would settle it, and mark the rewrites as conditional on those steps passing.

## 2. Reading numbers

- Click rate is people who clicked divided by viewers. Write both counts beside every rate.
- A rate over page visitors includes people who never scrolled to the copy, so it comes out low. A past rate over recipients is read on that basis, not set beside a rate over viewers.
- One slot ID or content ID can hold different copy over time. Before tying a number to a copy, confirm which copy was live then.
- A handful of people per arm does not decide a winner.

## 3. Evidence level for every candidate

| `근거 수준` | Means | Write with it |
|---|---|---|
| `수치로 관찰함` | Seen in a record that keeps the comparison conditions and the head counts | Surface, period, what it was compared with, denominator and numerator |
| `운영 보고` | Passed on without numbers, like 「반응이 좋아 이 문구만 남겼다」 ("it did well, so only this copy was kept") | When and by whom. No effect size |
| `새 가설` | Everything else, including a result carried over from another surface, audience or product | What you expect to happen |

Evidence covers only what was observed.

- A record shows a combination. If a title with a deadline and an amount beat a title that led with the condition, what won is 「마감과 금액을 함께 넣은 제목」, that title as a whole. The effect of the deadline alone, or of the amount alone, is unknown, and if the winner left the condition out, part of its clicks may come from people who did not see it. When title and description changed together, the difference belongs to neither one.
- A candidate that carries a winning combination over with a new date, amount or condition was not itself measured. It is `새 가설`, naming the record it follows and what differs from it.
- "No difference" is not evidence that a wording hurts.
- Write an effect that cannot be separated as 「검증 불가」 (cannot be verified), with the reason. Example: one arm's exposure was under the step 1 threshold, so wording and exposure cannot be told apart.
- A past p-value does not vouch for a new candidate. Put no performance figure on a new candidate.
- A number someone gave as an example in a meeting is not a measurement. If no record confirms that the proposed copy is the copy that ran, do not say it is.
- A recommendation names the scope its evidence covers: which surface, audience and period. A combination that won once is not the answer for every surface.

## 4. Values you were not given

- End date, amount, minimum condition, social-proof number: write a placeholder such as `{종료일}`, `{혜택금액}`, `{확인된 참여자 수}`. A value taken from a past experiment, or a plausible one, reads as the current policy.
- A candidate with any placeholder gets `게시 불가` (not publishable) beside its name. List the missing values once, under `미확인 조건`.
- Character limit unknown: give each candidate's length, and do not say it fits.
- Give enough candidates to choose from: the number asked for, or at least three that differ in angle (what the reader gets, who it is for, a real deadline) and not in one word. Where the given facts allow it, at least one of them uses only values that were given, so that something can go out as it is.

## 5. Facts of the offer

Copy that states a benefit or a condition is a promise. Check every candidate:

| Claim | Rule |
|---|---|
| Deadline | Urgency wording only when a real end date exists. No 「이번 달만」 ("this month only") or 「한정」 ("limited") for a benefit that is always open |
| What is given | Do not mix `적립`, `현금` and `포인트` (accrual, cash, points). 「즉시」, 「또」 and 「첫」 ("instantly", "again", "first") only when the real payout time, the condition for receiving again and the eligibility, in that order, support them |
| Conditions | A material condition such as a minimum amount or eligibility shows in the description or on the screen right after the click. It may leave the title; it may not be hidden |
| Social proof | Measured facts only. Region, period and the thing counted match the copy. The largest value is not shown as typical, and some cases do not become 「모두」 ("everyone") |
| Hidden value | Teaser copy such as 「???원」: the title still tells which benefit it is, and the click shows the real value and conditions. Its evidence level is `새 가설` |
| After the click | The landing screen continues what the copy promised. Do not recommend a path that skips a required consent step |

## 6. Comparison plan

Plan how to compare the candidates. Set only what copy comparisons usually get wrong:

- A control, and one change. Hold the description when comparing titles and the title when comparing descriptions. If several things change together, call it 「조합 비교」 (combination comparison).
- Same audience, period, allocation, surface and landing screen for every arm.
- Fixed in advance: the click-rate denominator (viewers by default), the follow-on action to watch (a first purchase, for example) and the observation window.

## Output

New copy, with one line per item in `전제`, `비교안` and `게시 전 확인` unless an item needs more:

1. `전제`: `지면`, `대상`, `기간`, `혜택`, `누른 뒤 화면`, `미확인 조건`.
2. `문구 표`, a table: `후보 | 제목 | 설명 | 가설 | 근거 수준`.
3. `추천`: the candidate to try first and why, and the scope its evidence covers.
4. `비교안`: `고정할 것`, `바꿀 것`, `대조군`, `누른 비율의 정의`, `뒤따르는 지표`, `지켜볼 기간`.
5. `게시 전 확인` (checks before publishing): `글자 제한`, `사실과 정책의 일치`, `종료일`, `사회적 증거 숫자의 출처`, `누른 뒤 화면`.

Fixing live copy:

1. `진단`: `문제 유형`, `판정에 쓴 수치` (the numbers the verdict rests on), `지금 문구`.
2. `개선안 표` with `변경 전 | 변경 후 | 가설 | 근거 수준`. When the type is `문구`, `문구에서 걸리는 것` (what fails in the copy) comes before it.
3. When a step failed or is `확인 불가`: `권고`, what to fix first outside the copy, or the numbers to get.
