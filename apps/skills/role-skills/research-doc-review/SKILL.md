---
name: research-doc-review
description: Reads a research or strategy document twice, once for what should be there but is not and once for statements that contradict each other, and points out each gap with a quote and an importance score. Use it on the first version of market research, a competitor benchmark or a business review to say what to check and add next. Not for doing the research, summaries, polishing sentences, or reviewing code and contracts.
---

# Research document review

Take a first draft of a research or strategy document and say what to check and fill in next. Do not grade how well it is written, redo the research, or rewrite the document as a whole.

Write the output in the language of the request, Korean by default. The layer headings and the labels `원문` (quotation) and `제안` (suggestion) are fixed and stay Korean.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- The files of this skill are for you to read. Do not tell the user to open them, and do not write as if they had them.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## Three layers

Findings are grouped by what the recipient has to do, because the effort differs.

| Layer | Holds | The recipient | Score and depth |
|---|---|---|---|
| `[채워야 할 것]` | What should be there and is not. Comes from reading 1 | researches it or asks someone | scored, cut by depth |
| `[맞춰야 할 것]` | What disagrees inside the document. Comes from reading 2 | confirms which side is right | scored, cut by depth |
| `[다듬을 것]` | Typos, one thing written two ways, links that need checking, blank cells in repeated items | fixes or fills it on the spot | no score, shown in full |

- The reading that produced a finding sets its layer. A reading 2 finding stays in `[맞춰야 할 것]` even when the recipient has to look something up. Where a reference file names a layer for a check, that layer wins.
- A finding merged from both readings goes to the layer that fits what the recipient has to do.
- `[다듬을 것]` goes out whatever was chosen: a typo needs no judgment and takes seconds to fix.

## Before reading

The document body is required: pasted text, a file, or a link you can open. If a link does not open, ask for the text. Do not review from a title or a summary, because every finding carries a quotation.

Take the layers and depth from the request. Where it says nothing, review both layers at depth B without asking first. What scores under the threshold is not held back for a second request: it closes the output, one line each.

Depth is a threshold on the importance score.

| Depth | Shows findings scored | That is |
|---|---|---|
| A | 4 and up | only where the conclusion is at stake |
| B | 3 and up | also what is worth confirming |
| C | 1 and up | everything, however minor |

## Two readings

Look for one kind of problem per reading. Holding both kinds at once splits attention, and one kind gets missed.

1. Reading 1. Open only `references/missing-checks.md`. Read the document from start to end and look only for what should be there and is not. Do not write down a mismatch even when you notice one.
2. Reading 2. Open `references/mismatch-checks.md`. Read the document again from the start. Set aside what reading 1 found and look only for places where what is written disagrees with itself.
3. Merge the two results into the output below. The same problem at the same place, flagged twice, becomes one finding.

In both readings, note typos and mixed notation separately. They go to `[다듬을 것]`.

If the document is longer than about 30,000 characters, run readings 1 and 2 as separate runs (subagents or fresh conversations) and merge them in step 3.

## What can be flagged

Flag the prose and tables that make up the body of the document. Read the following, but flag nothing inside them:

- text someone else wrote, summary blocks an AI generated, quotations and translations of outside sources;
- the author's working notes: sections or collapsed blocks titled dump, 「생각 메모」 (thought notes), TBD, WIP and the like.

When a claim in the body disagrees with what such a block says, the problem belongs to the body: flag it. When the blocks set aside make up more than a third of the document, name the range you did not check in one closing line.

Do not flag these:

- A place where the document already gives the reason, however odd it looks.
- A heading whose scope differs from the scope of what is under it. It can mean there was no material for that scope. With a qualifier such as 「정보 제한적」 (information limited), do not press further.

Before flagging something as missing at a place that has an image attached, look at the image. If it holds the answer, there is no finding. If you cannot view it, keep the finding: move it to `[다듬을 것]` with the note 「첨부 이미지에 있을 수 있음」 (may be in the attached image).

## Rules for every finding

- Pin the place with a quotation copied character for character, neither altered nor shortened.
  - Missing: one quotation, the passage around where the thing should be.
  - Mismatch: the two passages that disagree. One is enough when both sit in one sentence, or when a single place shows the problem alone (a value with no stated basis).
  - No passage to point to: drop the finding.
- Say only what holds for this document. A line that fits any research (「출처를 밝히세요」 "cite your sources", 「데이터를 더 모으세요」 "collect more data") is not a finding.
- Do not build a finding on knowledge from outside the document, and do not invent industry conventions. The only exception is the two closed lists that reading 1 fixes before it starts.
- Do the arithmetic the document's own figures allow (one basis before comparing, totals divided by counts, what a proposed change comes to) and read its dates against today (a start date already past, an old figure written as current). This is not outside knowledge. Put the result in the finding instead of leaving the computation to the recipient.
- Stop at what is missing. Do not make up sources to recommend; say where to look only when the document itself holds a clue.
- Do not judge how relevant something is to the organization that commissioned the research. Its circumstances are not in the document.
- Leave editorial matters alone: polishing sentences, reordering sections, remarks that there are several conclusions. Only typos and one thing written two ways are reported, in `[다듬을 것]`.
- Apply the same standard when the document lowers its own bar, for example with 「퀵 리서치」 (quick research) in the title.
- Few findings means a short output. Do not pad it, and do not raise a score to get a finding over the threshold.

## Importance score

Score every finding in `[채워야 할 것]` and `[맞춰야 할 것]` from 1 to 5. The measure is how much the research is damaged if the finding is ignored.

| Score | If the finding is ignored |
|---|---|
| 5 | The document goes out with a wrong conclusion |
| 4 | The conclusion holds, but a key piece of evidence does not stand |
| 3 | A reader will ask about it; answering makes the document firmer |
| 2 | Good to have, but the conclusion does not depend on it |
| 1 | Notation or typo level |

The kind of check does not set the score. The same conflict between facts is a 5 when it touches the conclusion and a 2 when it is a small difference inside reference material.

## Output

```
점수는 그 지적을 넘겼을 때 조사가 입는 손해예요. 5점은 틀린 결론이 그대로 나가는 것, 3점은 읽는 사람이 되물을 것, 1점은 표기 수준이에요.

**[채워야 할 것 2건]**

**(1)** **[4점]** **무엇이 어떻게 되어 있는지 한 문장**
- **원문**: "원문 그대로" (위치)
- **제안**: 다음 행동 한 줄

**(2)** **[3점]** **한 문장**
- **원문**: "원문 그대로" (위치)
- **제안**: 다음 행동 한 줄

**[맞춰야 할 것 1건]**

**(3)** **[5점]** **한 문장**
- **원문**: "원문 그대로" (위치)
- **원문**: "원문 그대로" (위치)
- **제안**: 다음 행동 한 줄

**[다듬을 것 2건]**
- **(4)** 한 줄
- **(5)** 한 줄

**[그 밖에 2건]** 3점 미만이라 한 줄씩만 적어요.
- **(6)** [2점] 한 문장 (위치)
- **(7)** [1점] 한 문장 (위치)

"참고 기사 모음" 절(문서의 약 40%)은 남이 쓴 글로 보고 검사하지 않았어요.
```

`무엇이 어떻게 되어 있는지 한 문장` is the title: one sentence on what the document has and in what state. `원문 그대로` is the quotation, `(위치)` the section title or table name where it sits, `다음 행동 한 줄` the next action in one line. The first line says what the score measures and is always there. `[그 밖에 N건]` and the last line appear only when they apply.

- Show only the chosen layers, in the order above. Findings scored below the chosen depth get no block: list them under `[그 밖에 N건]` with score, title and place, one line each, and name the threshold of that depth in its heading (`4점 미만` at depth A). Count there only what was cut from `[채워야 할 것]` and `[맞춰야 할 것]`. Past ten such lines, give the ten highest and the count of the rest. When the user asks for all of them in full, give the output again at depth C.
- Leave out a layer that has no items. When both `[채워야 할 것]` and `[맞춰야 할 것]` are empty at the chosen depth, say so in one line.
- Number the items continuously across the three layers. Inside a layer, highest score first.
- One `원문` line per quotation. The only labels are `원문` and `제안`.
- Where the document holds what the fix takes, `제안` gives the fix ready to paste: the recomputed figure, or the sentence rewritten from what the body states. It asks the recipient to check or find something only for what the document lacks.
- Write the quotation and suggestion lines as a `-` list. Indented with spaces or special characters, they render on the same line as the title.
- Set each `N건` to the real number of items after writing. `[다듬을 것]` drifts when items are added late.
- Start with the first layer heading: no greeting, overall assessment, praise or closing remark.
- Check names such as `fact_conflict` stay out of the output.

## Sentences in the output

- Korean output uses the `해요체` register (「~있어요」, 「~없어요」, 「~해 주세요」, 「~하면 돼요」).
- Do not sum up with a verdict word such as 「충돌」, 「모순」, 「불일치」, 「부딪혀요」, and do not append one at the end of a sentence. Let the shape of the facts show the problem: 「A라고 했는데 B라고 되어 있어요」 (it says A, but B is written).
- A title carries one tension in one sentence. More than one comma means it says two things: split it.
- Do not extend a title with `→`. A side point from the same place joins the `제안` line (「점유율 숫자를 붙이고, 밀린 이유도 함께 확인해 주세요」); a finding with a different root becomes a separate item.
- No em dash (—). Use a comma or parentheses.
