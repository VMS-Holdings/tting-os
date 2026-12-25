---
name: writing
description: Writes result reports and shared documents starting from the reader's decision, edits existing text without changing its meaning and compares it with the original, keeps a team glossary and checks text against it, and turns people's corrections into rules for next time. Use it to share an analysis, experiment result, meeting record or incident review with colleagues who do not know the work, or to polish a report or notice whose meaning must not change. Not for translation, summaries, spell checking, design documents, customer replies or web pages.
---

# Writing

Work on prose that other people will read: write a report or a shared document from the decision its reader has to make; edit text that exists without changing what it says; keep a team's terms in one glossary table and check texts against it; turn a person's corrections, in an edited draft or piled up in memory, into rules for the next text. The facts, the numbers and the strength of every claim belong to the source or the author. This skill does not restyle a whole text to sound human, does not judge whether a number is right, and writes down a rule only after the user picked it.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- The scripts and files of this skill are your tools; "Scripts" below says how to use them, also where nothing can be run. In what you tell the user to do, do not write as if they had this skill's scripts or files. When they ask for a command or a check itself, give it and say that it needs this skill's scripts.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## Tasks

Pick the row by what the request asks for and read its file to the end before starting. Paths are relative to this skill's folder.

| Task | Read | Script |
|---|---|---|
| Write a results report or a document for sharing from an analysis memo, an experiment result, a meeting record or an incident record: what goes in, in which order, what is cut or moved to an appendix | `references/report.md`. Also `references/document-kinds.md` when the text is not a results report (proposal, requirements, policy, meeting record, incident retrospective, tech share) or a document you were given is being converted. Also `references/chart-choice.md` when a number could be shown as a sentence, a table or a chart | none |
| Edit text that exists, fixing only the AI habits a reader has to decode. Or compare an edited text with its original | `references/edit.md`. Also `references/habits.md` before marking the sentences to fix, and `references/meaning-shifts.md` when comparing edited sentences with the original | `scripts/fidelity_check.py` |
| Check a text against the team glossary, put a corrected expression into the glossary, create a glossary, or hook the check in before texts go out | `references/terms.md`. `references/glossary-template.md` is the file to copy when a glossary is started | `scripts/term_check.py` |
| Compare an agent's draft with the version a person edited and extract rules for next time | `references/learn-from-edits.md`. Also `references/terms.md` when a picked rule goes into the glossary | `scripts/edit_diff.py` |
| Move corrections, pitfalls and procedures that piled up in memory into a skill document, then tidy the memory | `references/memory-to-skill.md` | none |

When a request sits between two rows:

- Order, sections or what is left out change: report. Only sentences change: edit.
- The complaint is a habit of the writer (dashes, arrows, `핵심은`, memo-style line ends): edit. The complaint is a named word or spelling that has to be the same everywhere: glossary.
- What is at hand is a remark about a word: glossary, also when it is meant for the next texts. What is at hand is an agent's draft and the version a person edited: learn from edits.

## Rules for every task

A report is new text: it chooses what to keep and words it freely for its reader. An edit works on somebody's text: it changes what was flagged and lists what it takes out. A rule below holds for both unless it names its tasks.

**What stays in the text keeps its meaning.** A smoother sentence that loses one of these says something else.

| Stays the same | How it gets lost |
|---|---|
| Numbers with their unit, period and population | Business days (`영업일`) become calendar days; a figure the source does not hold appears; a ratio loses the group it was measured on |
| Quotations, code, logs, error messages, screen copy | Reworded because they read like translationese. They are evidence |
| Qualifiers and conditions | `약`, `일부`, `대개`, `최대`, `~만`, `모두`, `~ㄹ 수 있다` dropped; `초과` for `이상`; `또는` for `그리고` |
| Strength and status of a claim | Possible becomes certain, proposed becomes decided, in progress becomes done, 「유의하지 않음」 (not significant) becomes 「차이가 없어요」 (no difference) |

**Text that exists changes only where the task flagged it** (an edit, a glossary check, a second round on a posted text). Everything else stays as written, even when it looks awkward: text outside the scope the user set, a sentence that matches no habit, a sentence with no glossary hit (a glossary check leaves 「핵심은」 alone), a sentence a person already corrected.

**Nothing is invented.** A value, a date, a name, a reason, a next step, an owner, an approval or a team term that the material does not hold is not written. Say what is missing. Ask only when the answer changes what you would write; otherwise take the default the task file names and say that you did.

**Numbers, names and register differ by task.** Do not carry one task's rule into another.

- Numbers: a report uses the digits its reader needs and may compute the difference of two source values. An edit adds no figure and keeps the digits of the original, except for a shortening it lists as intended.
- Names: a report rewords or drops internal names for its reader. An edit keeps every name the original uses. A glossary check replaces exactly what the glossary bans.
- Register: what the user set comes first. Text that exists keeps its own register. A newly written report is in `해요체`.

**Where a correction is recorded** (glossary and learning tasks). When someone corrects a text (a remark, a review comment, an edit of an agent's draft), fix the text first. Then decide where the correction lives on:

| The correction is about | Record it as |
|---|---|
| A name, abbreviation or spelling: one word or fixed phrase replaced by another | A glossary row. `references/terms.md` picks the table |
| Wording no word list can hold: endings, particles, word order, long or dense sentences, translationese, noun strings, a notation no pattern can express, a habit such as dashes or `핵심은` | A writing rule in the team's style document or the skill document for that kind of text, not a banned word |
| The make-up of a document: paragraphs or sections added or removed, order, table layout, a line split into a sub-list | A standard for that kind of document, proposed only after two or more documents of the same kind were changed the same way |
| A number, a fact, a conclusion, a link | Nothing. It belongs to that one text. A replaced link or data source in a text that recurs is the exception: keep it for the next text of that kind |
| One sentence of one document and nothing beyond it | No new rule. Add it as an example under the general rule that explains it; write a rule broader than the remark only when no such rule exists |
| What a word means | Not here. Definitions live in the team wiki or a concept document |
| How one person wants the agent to work | Memory, not a shared document |

**Show first, write after.** Glossary rows, rule candidates and memory moves are shown to the user, and only what the user picked is written. A rule document kept in a repository (a glossary, a skill document) changes through that repository's change procedure, a branch and a PR, not by editing the file in use. A finished text is posted or sent only when the user asked for that.

**Scripts.** The three scripts use the Python standard library only and do not modify files. Run them as the task file shows, for example `python3 scripts/term_check.py --help`. When a script cannot be run, do its comparison by hand with the task file. A check that did not run is not reported as run.

## Inputs, language, result

- Keep the "before". Editing and comparing need the untouched original as its own file. Save it before changing anything, and save an agent's draft right after posting it. Without it there is nothing to compare with.
- Read the material to its end, not its summary: corrections, decision tables, footnotes, appendix and exceptions change what the summary says.
- The output is written in the language of the request, Korean by default. Labels and verdict values that the task files put into the result in Korean are fixed: use them as written.
- Each task file ends with the shape of its result. In all of them, name what was left out of the material, what could not be confirmed and what the user has to decide.
