# Adding results to an existing spec

Open this when a phase, an experiment or a prototype has produced results that belong in a spec that already exists. Edit that document, not a new one, and leave what the request does not concern as it is. A new spec written from material that already holds results uses only "What a result carries" below.

## What to edit

- The phase's 「결과」, and its `상태` in the roadmap table. `상태` follows the phase rule in `SKILL.md`: it records the verdict on the exit question.
- 「요약」, if the result changes the conclusion. Change the sentences the result changes and keep what still holds, such as what is already applied. It stays at three to five sentences and says first what was judged.
- The design text, if a design change is now settled. Write the change where that design is described, not only in the result.
- 「열린 질문」 and 「위험과 되돌리기」. Mark a question the result answers `해결됨` (resolved). What the result leaves unknown is a new question. A risk entry says what happens if the answer turns out bad and how to respond, and links to that question. A response nobody has decided yet is written as `제안`, not as a rule.
- Every sentence and verdict that depended on the answer. Rewrite each to the current state: an old unsettled sentence and the new conclusion must not both read as valid.

## What a result carries

A result comes with a link to its evaluation record and with its conditions. A link or a condition the material does not give is marked as missing, not filled in.

| Evaluation | Conditions |
|---|---|
| A/B experiment | experiment id, period, group sizes, effect size, and the uncertainty measure its analysis method produces. A p-value only if that method produced one |
| Offline evaluation or prototype | dataset, baseline, verification conditions |

- Do not report only the metrics that improved. Metrics that got worse, metrics with an uncertain verdict and guardrail metrics are written too.
- The conclusion and the metrics the verdict rests on stay visible. The full metric table is folded.
- Follow-up work becomes a folded table that says which phase took each item over.

## Before reporting

Run the six review checks in `SKILL.md` on the places you edited and on the places that changed because of them (「요약」, the roadmap table, 「열린 질문」). Sections you did not touch are not reviewed.
