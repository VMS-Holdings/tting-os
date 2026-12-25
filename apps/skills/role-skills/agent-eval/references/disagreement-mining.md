# Finding errors in the cases where models disagree

For a classifier or labeller in operation where, next to the primary model (`주 모델`), several comparison models (`견줄 모델`) ran on part of the same input. Mine the cases where their verdicts differ, have a person review them, fix the rules, and measure again after deploy.

## Order of goals

Agreement between models is a proxy. Raising it by making the primary model resemble the comparison models ends with the cases all models get wrong together never being caught. The goals, in this order:

1. Accuracy as judged by the person in review
2. Fewer unanimous dissents (`만장일치 반대`: every comparison model gives the same answer, and it differs from the primary model's)
3. No regression in any category (`갈래`)

## One round

| Stage | What happens | Output | Stop for |
|---|---|---|---|
| Measure | Compute agreement and per-category metrics and compare with the last round | `metrics.csv` | |
| Mine | Draw the disagreeing cases and build the review screen | `review.html` | The person's review |
| Apply | Tally the review verdicts and draft rules | `verdicts.csv`, rule draft, change proposal | Approval of the rules; merge and deploy |
| Confirm | After deploy, compare before and after per category on the new results | Confirmation report | |

Each round (`회차`) gets a dated folder for its outputs. When called without a stage, look at which outputs the latest folder holds, work out where the round stopped, and say what comes next. Outputs a person reads are CSV; intermediate files passed between scripts are JSON.

## Measure

- Take statistics from one run with the same settings and the same line-up of models. Runs differ in both.
- The same item arrives more than once through retries. Use the latest row per item.
- Do not write model names down; read them from the settings of that run. The line-up changes with every deploy, and past runs contain models that no longer exist.
- With fewer than 500 comparison samples, say that the statistics are hard to trust and ask whether to go on.
- Compare with the last round per category. Mark a category whose rate of unanimous dissent went up as a regression candidate.
- In a report write labels by the names people read. Abbreviations and ids stay inside queries.

## Mine

- Take every unanimous dissent, and the frequent pairs (`짝`) among the majority-vote disagreements. Keep the review at 100 to 200 cases. If there are more, draw a representative sample per pair and report how much was cut.
- Leave out items already in the gold set (`정답 묶음`). No case is reviewed twice.
- The review offers four verdicts: `주 모델 정답` (primary model right), `견줄 모델 정답` (comparison models right), `둘 다 오답` (both wrong), `정의 모호` (definition unclear). It has one flag, `판정이 애매함` (hard to call), and `둘 다 오답` asks for the correct answer.
- An axis with more than 9 values keeps all its values: the screen asks right or wrong first and asks for the correct answer only when wrong. Build the screen as `references/review-screen.md` says.
- Open the screen for the person and stop.

## Applying the review verdicts

- The gold set takes only labels a person was sure are correct. `정의 모호`, items flagged `판정이 애매함` and `둘 다 오답` without a settled answer stay out of it and remain in that round's `verdicts.csv`.
- The gold set is append-only. A correction is a new row, and reading takes the latest row per item and axis.
- Rows added from this review have `sampling` set to `disagreement_mined`.
- For `둘 다 오답`, treat the reviewer's answer as a candidate and add it after settling it with the user.
- Per pair (primary model's value → correct value), tally the primary model's error rate and the share of `정의 모호`, and show it.
- A pair where `정의 모호` is 30% or more is left out of the rule draft and reported separately as a definition to settle.
- A pair that swings both ways about equally (A to B and B to A) signals an unclear definition. A priority line does not draw the boundary there; the verdicts only keep swinging. Ask the user for the definition.
- Draft a rule only for pairs where the primary model's error is confirmed. Before approval, change no file.
- Apply only approved rules. If the same prompt lives in several settings, change all of them the same way. Post the change proposal as a draft and stop. Merge and deploy are the user's.
- Before merge, run the new prompt on the gold set and measure what it fixed and what it broke: `references/change-check.md`, "When wording changes". The rule was written from its evidence cases, so what it fixed is counted on the other rows.

## Wording a rule

- Write a priority rule by what the text asks of its reader. A rule that leans on the words present reacts to background explanation. For travel-booking inquiries, 「환불과 일정 변경이 둘 다 나오면 환불 우선」 ("if refund and rescheduling both appear, refund wins") is such a rule: 「환불은 이미 받았고, 같은 숙소를 다른 날짜로 잡고 싶어요」 is a new-booking inquiry, and 「날짜를 바꾸려다 안 돼서요, 환불해 주세요」 is a refund inquiry.
- After writing a rule, put the cases cited as its evidence through it first. Look for samples the rule sends somewhere other than where the person put them.
- Aim with one priority line instead of rewriting a definition. A rewritten definition moves verdicts that were not aimed at.
- Write a definition in general form and put concrete cases in the example field. A name that came from one error (a lodging, a place) is generalised before it goes in.
- A category with sub-categories gets one sub-category that takes the rest. Without it, an item that fits none of the sub-categories is judged as the parent category.

## Reading the review result

- When the answers reviewers typed cluster on one topic, read that first as missing vocabulary, not as errors. If the category name does not stand for that vocabulary, the reviewer marks the verdict wrong even though the description covers it. Group the clustered phrases, count them, and decide whether to create a category or a value.
- When an overall rate is estimated from a stratified sample and the remainder stratum, the one with no stratifying signal, is over 30% of the whole, review more of that stratum at random. In one case a stratified review estimated 69% and a full reclassification gave 49%.

## Confirming after deploy

- With fewer than 1,000 comparison samples in the new run after deploy, say the sample is short and ask whether to look now or wait.
- Use the rate of unanimous dissent to see whether the pairs aimed at went down and whether another category regressed. A regression is written down as a target for the next round.
- Save the result as `metrics.csv` in a new dated folder. It is the baseline of the next round.

## What this signal cannot see

- Unanimous dissent does not catch a bias in which the models are wrong together. Every 3 to 4 rounds, propose adding a review of a random sample that a person labels first with the model output hidden. Those rows are `blind_random`.
- A mined sample fits watching regressions on hard cases. It does not show whether a new rule fires too often on easy ones. Draw about 1,500 recent items at random, run each once with the old prompt and once with the new one, and look at the verdicts that flipped.
