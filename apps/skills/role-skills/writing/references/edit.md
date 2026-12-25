# Edit text that exists, or compare an edit with its original

The facts, the numbers, the claims with their strength, and the register belong to the author. This task touches only sentences a reader has to decode, and then checks by script that the edited text still says what the original says.

## Inputs

- The scope. When the user set one (「이 문단만」, 「지적받은 곳만」), everything outside it is read only. When a remark can be read both as 「더 채워라」 (add more) and as 「빼라」 (take out), ask before touching anything.
- Four lines. Fill them from the text when it tells. Ask only when it does not tell and the answer changes what you would fix.

| Line | Question | What it decides |
|---|---|---|
| `독자` (reader) | Who reads, and how much do they know about this work | Which terms get an explanation |
| `매체` (medium) | Document, notice, messenger post, commit, PR body | Who decides form and register |
| `위험도` (risk) | What goes wrong when a wrong sentence goes out | How strictly to compare |
| `보존 대상` (preserved) | What may not change | Numbers, names, quotations, code, conditions |

## Steps

1. Save the original as a file. If it is a file already, keep a copy.
2. Read `references/habits.md`. Then read the text to its end and mark, sentence by sentence, which of the five habits it matches. A sentence that matches none is not touched.
3. For every marked sentence, check the two conditions of the next section. Fix only the sentences that meet both.
4. Save the edited text as another file and compare it with the original by script.
5. Handle each line the script reports. Revert where the meaning changed; note the changes you intended.
6. Compare by hand what the script cannot count, with `references/meaning-shifts.md`. A clean run does not end the comparison: the script sees counts and symbols only.
7. Give a verdict and return the result in the shape at the end of this file.

A request that only asks to compare a text someone else already edited with its original starts at step 4.

## Decide whether to fix

A matched expression is not yet a reason. Fix a sentence only when both hold:

1. You can say in one sentence what trouble this sentence gives the reader. 「번역투라서」 (it is translationese) and 「AI 가 자주 써서」 (AI writes this a lot) are not reasons. Name what happens to the person reading: 「주어가 사물이라 누가 하는지 알 수 없다」 (the subject is a thing, so nobody can tell who acts).
2. The fixed sentence carries the facts, the strength and the conditions of the original sentence unchanged.

If you cannot name the trouble, leave the sentence. If no sentence needs fixing, the verdict is 「통과」 and the original goes back unchanged. The most common failure is touching sound sentences because an edit was asked for: every extra change is one more thing a reviewer has to reread and one more place where meaning leaks. A sentence that would get worse by following a rule also stays.

- A sentence is not deleted for one word in it. Deleted whole for its connective or its verdict, it takes along the number only it held: 「결론적으로 개편 뒤 결제까지 걸리는 시간이 12초 줄었다」 deleted for 「결론적으로」 loses the 12 seconds.
- When only the formatting is wrong (bold, dashes, the shape of quotation marks), fix the formatting and do not rewrite the paragraph.
- Add nothing the original did not have: stock phrases, a closing line, metaphors, parallel constructions, new names, decorative connectives, and hedges, opinions or asides meant to sound human. A judgment the original did not make is a new claim, and an assertion turned into a hedge has a different strength. The one exception is a connective that restores a condition or a contrast cut when a sentence was split: that relation was there.
- To make a text shorter, take content out. Dropping predicates or packing a causal chain into one technical word is compression without the dash, and shortening is where conditions and qualifiers get deleted first.
- The name the original uses stays. Swapping an established term for another Korean word (`테이블` to `표`, `버전` to `판`) makes the reader trace it back. If the reader may not know the term, add its meaning once and keep the name.
- After the last fix, ask once 「이 글이 왜 아직 기계가 쓴 것 같은가」 (why does this still read as machine-written) and take out any signal you put in yourself. Ask it only once: asked again, it makes you touch sentences that were not marked.
- What is wrong or missing in the original itself, such as a case a rule does not cover or figures and units that do not fit together, is not fixed. Name it under `확인할 것` when a reader would act on it.

## Compare by script

```bash
python3 scripts/fidelity_check.py <original file> <edited file>
```

| Block of the output | What it reports | What to do |
|---|---|---|
| `변경률` (change rate) | The share of characters that changed, and how many original sentences changed or disappeared | Over 30%: go back to the diagnosis and revert the sentences that were not marked. Over 50%: stop and tell the user |
| `대조` (contrast) | Counts that differ between the two texts for numbers with units, quotations, code spans, URLs, qualifiers, negations and causal expressions, as `빠짐` (missing), `더해짐` (added) or `단위가 바뀜` (unit changed) | Decide line by line whether the change was intended |
| `관문` (gate) | Dashes (`줄표`), arrows that stand for a sentence (`화살표`) and `=` compression (`등호 압축`) left in the edited text | Rewrite them as sentences until the block shows 0, apart from the exceptions below |
| `후보` (candidates) | Expressions crowded in one place, phrases repeated three times or more, words that look like metaphor names | Read each against the two conditions above and decide |

Exit codes: 0 clean, 1 something to look at, 2 change rate over 50%, 3 usage or file error. Candidates do not change the exit code.

- A `대조` line you intended (filler that went out with a verdict, a document number you decided to drop, rounding done for the reader) becomes one line under `의도한 변경`. A line you did not intend is reverted. A line you cannot place goes under `확인할 것`.
- Under a `빠짐` line the script prints the original sentence that held the item. Restore the item from there.
- The gate leaves arrows between numbers (`31% → 44%`) and range dashes (`10–15`) alone, and does not look into tables, quote lines, quotation marks or code. A symbol that has to stay because it is in someone else's text goes into quotation marks or a code span, which shows that it is data. When a unit such as 「건」 or 「일」 stands before the symbol, as in `120건 → 96건`, the gate prints the line all the same; that one may stay.
- Over 50%, the edited text is not returned as a finished version. Say that the touch-up became a rewrite and let the user decide whether to go back to a version in which only the marked sentences are fixed.
- The change rate counts characters, so it can stay under 30% when nearly every sentence was edited. If more sentences changed than the diagnosis marked, unmarked sentences were touched.
- A repeat candidate that says `원문 0번` and a gate line that says `고치면서 새로 생겼다` are things you put in. Take those out first.
- A candidate is a place to read, not a hit. People write these expressions too, and removing all of them damages the text. From which count to act and how many to leave is in the density table of `references/habits.md`, and most candidates start at those counts. Opening verdicts (「핵심은」), announcements (「다음과 같다」), memo-style line ends, middle dots and metaphor names are printed from the first one: judge those by the section of their habit.
- Incident reports, results reports with figures, and texts that state a policy or a promise never skip the script. One wrong sentence there shifts money or a promise.
- When the script cannot be run, compare every edited sentence by the items of `references/meaning-shifts.md`.

## Who decides the form

This task covers only how a sentence reads. Heading style, section layout and register are decided by the owner below. Where its convention differs from a remedy of this task, the convention wins: a PR body written in `해요체` is not moved into another template or register.

| Text | Form is decided by |
|---|---|
| Commit message | The repository's commit convention, read from recent `git log` |
| PR body | The repository's PR template and recent PRs |
| Issue and comment | The convention of that issue tool |
| Review comment | The comment format the review procedure fixed |
| Document, notice, messenger post | The register of the original. What the user set comes first |

When only a few sentences are fixed, they follow the register of that text. Unchanged sentences are not touched to make the register uniform, and headings and table cells written as noun phrases stay as they are.

## Shape of the result

The verdict is one of three. Its name decides what you return and is not printed: the answer opens with the verdict as a sentence in the user's words, such as 「이대로 내보내도 돼요」 or 「이대로 내보내면 안 돼요」.

- 「통과」 (pass): nothing to touch. For a polishing request the original goes back unchanged. For a compare request, say that the edited text can be used as it is.
- 「수정 후 통과」 (pass after edits): the text was edited, and the comparison shows no difference left, or only intended ones.
- 「확인 필요」 (needs confirmation): a sentence could not be fixed because it reads two ways or a fact could not be checked; or a difference is left that you cannot call intended; or the change rate is over 50%. The edited text is not returned as a finished version, and what has to be confirmed comes first.

```
<판정을 사용자의 말로 한 문장> (원문 14문장 가운데 5문장을 고침)

<고친 글 전문>

고친 곳: 어느 습관을 어디서 고쳤는지 3줄 이내
의도한 변경: 대조에 나온 차이 가운데 의도한 것을 한 줄씩
뺀 문장: 통째로 뺀 문장과 까닭
확인할 것: 고치지 못한 문장과 까닭, 사용자가 정할 일
```

Labels: `고친 곳` what was fixed (which habit, where, three lines at most), `의도한 변경` intended changes (one line each), `뺀 문장` sentences removed whole and why, `확인할 것` sentences that could not be fixed and why, and what the user has to decide. For a compare request the count in parentheses is of the sentences whose meaning changed: 「원문 14문장 가운데 3문장의 뜻이 바뀜」.
