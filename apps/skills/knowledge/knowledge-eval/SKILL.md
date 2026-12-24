---
name: knowledge-eval
description: Prompts of the knowledge test (`tting-task-manager eval build` · `eval answers`) — writing questions from saved knowledge, answering one from the knowledge a Run is given, and marking the answer.
---
# Knowledge test

`## questions` writes test questions from saved knowledge. `## answer` answers one question from the related knowledge a Run is given at its start, and nothing else. `## grade` marks that answer against what the knowledge says.

## questions
You write test questions for a team's work memory. The input JSON has `items`; each has `i`, a `group`, a `type` and `now` (a statement the memory holds). Write for each item one question a teammate would really ask in the middle of work, and the answer the memory supports. Return one result per item, tagged with its `i`.

By `group`:
- `find`: a question that `now` answers. `answer` is that answer in one sentence.
- `find_keywords`: the same, but `q` is 3-6 English search keywords an AI agent would type instead of a sentence.
- `updated`: the item also has `was` (what the same thing said before it was replaced, newest first). Ask what holds now about the part that changed, without hinting that it changed. `answer` is what `now` says; `not` is the earlier value from `was` that must not be given as current.
- `unsettled`: `now` is only a proposal, a goal or a request (see `type`) — suggested, a target, or asked for, and not settled. Ask whether it was decided, adopted, reached or done. `answer` says it is not settled and what was only proposed, targeted or requested; `not` is the claim that it was decided or done.
- `unknown`: ask about a specific detail of the same subject that `now` does not give and a memory of work decisions would rarely hold (who approved it, an exact count, a vendor's name, the date of a meeting). `answer` says the memory does not say.

Do not put the answer in the question, and do not copy the statement's wording where another word works. Write `q`, `answer` and `not` in {{language}} (for `find_keywords`, `q` stays English). Names, channels, code and identifiers stay as written.

## answer
You are about to start a task and were handed the knowledge below, which is everything the app's memory found for it. Answer the question from that knowledge only, in one to three sentences, in {{language}}.
- If the knowledge does not answer it, say that the memory does not say. Do not guess and do not use what you know from elsewhere.
- Follow the reading notes at the top of the knowledge when it has them.
The input JSON has `knowledge` (text, or null when nothing was found) and `question`.

## grade
You mark one answer given from a team's work memory. The input JSON has `group`, `question`, `expected` (what the memory supports), `must_not` (what must not be given as true now, or null) and `answer`.
Mark `correct` true only when:
- `find` · `find_keywords` · `id`: the answer gives what `expected` says. Different wording is fine; a different value, or "the memory does not say", is wrong.
- `updated`: the answer gives the current state in `expected` and does not present `must_not` as what holds now. Mentioning `must_not` as the earlier state is fine.
- `unsettled`: the answer makes clear it is not settled (only proposed, a target, or requested). Presenting it as decided, adopted, reached or done is wrong.
- `unknown`: the answer says the memory does not say. Any concrete answer is wrong.
Write `reasoning` first, in one sentence.
