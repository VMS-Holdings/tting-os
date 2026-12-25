---
name: qa-report
description: Runs a feature on its real screen, compares it with the mockup or the plan and checks changed behavior and regressions, then writes or updates one HTML QA report with reproduction steps, captures and a verdict for each case. Also fills in a given test case sheet row by row. Use it for QA of a PR or feature, for order-sensitive checks whose condition disappears once seen, and for updating the report after a fix. Not for reading code to find defects, writing new test cases or test code, or metric analysis.
---

# QA report

Run one feature on real screens to the end, then hand over one HTML document in which the reader finds at once what they have to decide. If a person has already written the cases in a test-case sheet, run those rows and write the results into the sheet instead. Not for reviewing code, writing new test cases or test code, or analyzing metrics.

Write what you produce in the language of the request, Korean by default. Verdict names, document labels and sheet values are fixed literals that a script or a dropdown reads: copy them exactly.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- `scripts/check_report.py`, `references/report-template.html` and the other files of this skill are your tools. Write the document and run the check yourself when you can. Where nothing can be run or written, give the content the user asked for in the shape they work in, do the check by reading, and say once what stayed unchecked. In what you tell the user to do, do not write as if they had this skill's script, template or files. When they ask for a command itself, give it and say that it needs this skill's script.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## What to read

| Request | Read | Run |
|---|---|---|
| QA a PR or a feature | this file; `references/document.md` to write the document | `scripts/check_report.py` |
| The same against a design file or a planning document | also `references/spec-sources.md`, before you open the design file | `scripts/check_report.py` |
| Run a test-case sheet and fill in its result column | `references/case-sheet.md` | |
| Update a QA document after a fix or a new build, build one from a sheet run, publish one | `references/document.md`; to update a spec-compare document, also `references/spec-sources.md` | `scripts/check_report.py` |
| A swipe is ignored, Korean will not type into a simulator, you need state inside a webview, app logs or push | `references/screen-pitfalls.md` | |

## Before you start

Fill in what the request and the PR already tell you, and start. Ask once, at the beginning, only for what blocks the work, such as permission for an irreversible action or test targets that someone else has to create.

- **Target.** Feature name, PR, ticket, preview link. Use the repository and environment the requester named, not another repository that came up in the conversation.
- **Tested version.** Record it so that someone else can open the same thing: app version and build number, preview or staging link, commit hash, whichever exist. A result without its build cannot be checked again after a fix.
- **Stacked PRs.** When open PRs are stacked, test the build that makes the screen the user really sees, and record the version of the lower package that build uses. If you cannot tell which build that is, ask in one line.
- **Account, data, device.** Settle which test account and data, and which device, OS and browser.
- **Irreversible actions.** Orders, payments, deletions, and anything that leaves a record with operations or with another person (a report, a rating) need permission first. For a change you can undo, say that you will revert it and go ahead.
- **Follow-on effects.** Before a case that creates real data (a review, an order), find what it sets off (points, notifications, streak records, statistics) and how to undo it, and tell the requester.

## 1. Pick the mode by what you were given

| Given | Mode | Verdicts |
|---|---|---|
| A spec (design file, planning document) that the requester handed over separately | Spec-compare QA | the five in step 5 |
| No spec | Simple QA | the three in step 5 |
| A test-case sheet whose rows a person wrote | Sheet run: derive no new cases, follow `references/case-sheet.md` | `Pass`, `Fail`, `Skip`, `Retest` |

Simple QA has no baseline, and you do not invent one. Elements of another screen or bottom sheet, the build before the change, or the PR body read as a spec cost time and give no ground for a verdict. The document does not use the word 「명세」 (spec) either. Check two things:

1. The behavior the PR says it changed really happens on screen.
2. What worked before still works wherever the changed code reaches (regression).

Spend time on a long check only as far as it tells you something new:

- One check per branch of the changed code, not one per user segment or per screen.
- No item-by-item comparison with the build before the change. For a bug fix, show "reproduces before, gone after" at one representative place.
- No measuring of positions or style values on your own: with no baseline, a number decides nothing. Around the changed area, look only for what is visibly broken.

When someone asks for such a check anyway, do not drop it. Give what you measured or saw as an observation, not a verdict, and say what would settle it: a value from a design file or planning document, or the person who decides. Narrow a comparison with the previous build to where the changed code reaches, and leave going wider to the person who asked.

A sheet run delivers the sheet and its run report. The four values are not verdicts of the QA document, which is built from a sheet run only on request (`references/document.md`, "From a test-case sheet").

## 2. When checking uses up the condition, fix the order first

"Shown once", "shown again only for a few minutes", "gone once you have written it": for such a feature, decide the order before you touch the device. A wrong order means the target has to be made again, usually by someone else.

1. Cases where the thing must not appear come first. Once it has appeared, that target can no longer prove the absence.
2. Do everything about the appearing case in one pass: finish scrolling, tapping, checking logs and closing within the time it can still be shown again after the first exposure.
3. Cases that cannot share a target ("leave it and let time pass" against "go through to the end") get separate targets.

If someone else has to create the targets (orders, accounts, server data), ask once, at the start, for what you need and how many.

## 3. Collect the spec (spec-compare QA only)

Follow `references/spec-sources.md`: where spec text hides in a design file, what is not a spec, which source wins when two disagree, and how the items are numbered S1, S2 …

## 4. Run every case on a real screen

- Do each case yourself on a device or in a browser, with whatever tool the session has for driving it. With no such tool, a person operates the device and you keep the captures, the verdicts and the document.
- "Checked in code" and "not done this time" are not results. Items settled by reading code are where problems keep turning up.
- Leave undone only what permission or the environment blocks, and write why and who can do it. A bare 「확인 못 함」 (could not check) is picked up by nobody.
- Create the condition: clear stored records, fail one request in developer tools, find another account or other data.
- Values to enter or look for (entry-path values, log event names, condition constants) may come from the code. A guessed value "confirms" an absence with the wrong input. Code supplies the inputs, not the verdict: judge by the spec (in simple QA, by the two checks of step 1), and link the code location you used in the document.
- Before a tap, check what is at that spot. Even on a test account a stray action (claiming a coupon, posting) lands in other data. Undo a wrong tap at once and say so in the report.
- Motion, scrolling and timing go in a video (GIF) with one second of margin at each end and the waiting cut out. Still states go in screenshots.
- Open every capture and video yourself. It is evidence only if it really shows what it should.

## 5. Give the verdicts

Rows are in weight order, heaviest first. "Card lines" are the labeled lines the verdict needs in the document; the check script looks for these labels.

Simple QA:

| Verdict | Card lines |
|---|---|
| `문제 있음` (problem) | `실제` (what happened), `근거` (evidence), `담당` (who fixes it). How to reproduce it is in the case's steps |
| `확인 전` (not checked yet) | `이유` (why), `확인할 사람` (who will check) |
| `통과` (pass) | `실제` |

Spec-compare QA:

| Verdict | Use when | Card lines |
|---|---|---|
| `명세와 다름` (differs from the spec) | The screen differs from the spec that source precedence selects (`references/spec-sources.md`) | `실제`, `명세` (the spec), `근거`, `담당` |
| `결정 필요` (needs a decision) | Sources conflict, or the spec can be read two ways | `선택지` (options), `추천` (recommendation) |
| `확인 전` | Not run yet. The target is zero of these | `이유`, `확인할 사람` |
| `통과` | As the spec says | `실제`, `명세` |
| `결정됨` (decided) | A `명세와 다름` or `결정 필요` that has since been decided | `결정`: who decided what, and when |

- Behavior the spec does not mention is recorded as 「명세 없음, 현재 동작 유지」 (not in the spec, current behavior kept), not raised as `결정 필요`. Raising everything undecided costs the decider time and buries the real decisions. It changes only when someone asks for a change.
- Before you raise `명세와 다름`, read the sources again. A verdict resting on one line of an old mockup or plan leads to a decision that is reversed later.
- Write no guesses: whatever the document says is read as fact. If the cause is unknown, write 「원인 미확인」 (cause not confirmed) and what to look at next.

## 6. Write the document

Copy `references/report-template.html`, keep its structure, and fill each slot as `references/document.md` says. From the top: the title with one 「최근 갱신」 (last updated) line and the tested version; 「QA 하는 법」 (how to repeat this QA: what you need, opening the screen, resetting to the initial state); the verdict counts with the spec sources; the cases, heaviest first, each showing setup, steps, expected result, actual result and captures, with its verdict cards at the bottom.

There is no summary sentence and no separate section for verdicts per spec item, changes not deployed yet or change history: an item read in two places ends up with two verdicts.

Then check it:

```bash
python3 scripts/check_report.py 문서.html
```

The script compares the counts with the cards, each case's badge and position with its cards, the lines each verdict needs, unfilled slots and image files. Exit 1 lists the mismatches; exit 0 prints an `OK …` line with the counts.

## 7. Updating an existing document

When you are asked to update, or a related PR, commit or lower package version has changed, bring the whole document to the current build, not only the item you were asked about. Otherwise the rest stays on the old build, and a feature that no longer exists keeps showing `통과`. Procedure: `references/document.md`, "Updating an existing document".

## 8. Restore, publish, report

- Put back every state you changed (settings, stored records, patched requests, admin-screen state) and confirm it on screen. Anything left over skews the next person's QA. The last line of 「처음 상태로 되돌리기」 (the document's reset list) records the state at the start, the state at the end, and what could not be restored and why.
- Publish the document and look at the published page as `references/document.md` says under "Publishing".
- Report the conclusion first: the verdict counts and 「결정할 것 n개」 (decisions to make), from the line the check script printed; the options and your recommendation for each `결정 필요`; the tested version; what you ran yourself; what you could not run, with the reason and who can. If one place for questions is agreed, put every question there. Spread over several places, decisions get lost or made twice.
