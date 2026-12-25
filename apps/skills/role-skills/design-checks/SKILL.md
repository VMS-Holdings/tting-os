---
name: design-checks
description: Gives an agent that cannot see the screen an order of checks while it builds or fixes UI in code, renders diagrams, banners and redrawn screens to look at them, matches a requirements document with the screens line by line, and writes design guides that agents can follow. Use it when you write a screen in code, choose the words for buttons, empty states and failures, fix what a designer pointed out, or decide whether a mockup can be handed over. Not for QA of a running feature, choosing a chart type, or logo and brand design.
---

# Design checks

For an agent that does design work without eyes: it has not seen the mockup, the rendered screen or the exported picture unless it renders one and opens it. The skill covers four tasks and holds two lines in all of them: nothing is called right, identical or complete without the check that decides that claim, and no value, label or copy is invented.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- The scripts and files of this skill are your tools. Run them yourself when you can. Where nothing can be run, count the same items by reading the source and say once what stayed unchecked; what only a rendered picture can settle is under "What each check decides". In what you tell the user to do, do not write as if they had this skill's scripts, its files, or the files its steps produce. When they ask for a command or a tool itself, give it and say that it needs this skill's scripts.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## Tasks

Read the task's file to the end before starting. Paths are relative to this skill's folder; the scripts need Python 3 and nothing installed.

| Task | Read | Script |
|---|---|---|
| Build or fix a screen, a component or UI text in code while the result cannot be seen; fix what a designer pointed at | `references/build-ui.md` | `scripts/static_check.py` |
| Check output that can be rendered: a diagram drawn by coordinates, an image stretched to several sizes, a live screen ported into a design tool, slides exported to images. Also turn what such checks caught into placement rules | `references/rendered-output.md` | `scripts/overlap_check.py`, `scripts/png_check.py` |
| Before review or handoff, split a requirements document line by line, map each line to the drawn screens and give a verdict | `references/requirement-coverage.md` | `scripts/check_table.py` |
| Write a design or brand guide an agent can follow, or repair one that agents keep breaking | `references/design-guide.md` | `scripts/check_artifact.py` |

The task file says when to open each of these:

| File | Open when |
|---|---|
| `references/build-rules.md` | building: fallback values, measuring, states over time, wording, what to remove, consistency with neighbouring screens |
| `references/composition.md` | a new feature, a UX change, or a visual change whose layout is still open |
| `references/causes.md` | a person pointed at a defect in a screen or its wording |
| `references/diagram.md` | boxes and lines placed by coordinates, or an animated flow made of captured scenes |
| `references/image-set.md` | one master image stretched to several sizes, or placement rules for such a set |
| `references/screen-port.md` | a live screen redrawn as editable layers in a design tool |
| `references/figma-pitfalls.md` | a capture of something drawn through Figma's plugin API shows blanks, black fills, or clipped or distorted elements |
| `references/missing-states.md` | requirement coverage, step 2 |
| `references/guide-template.md` | writing a guide: the template to copy and fill. It is Korean because it becomes the user's document |

## Rules for every task

### What each check decides

| Check | Decides | Does not decide |
|---|---|---|
| Script | what can be counted without looking: source text, coordinates, PNG files, the rows of a table | real size and alignment, content drawn at run time, the middle of a transition, whether a verdict in a table is right, composition and hierarchy |
| Render | whether the output matches its reference, once opened as a picture and placed next to it | a state that was not rendered |
| Table | whether every line of a document has its screen: one row per line, quoted as written | whether that screen looks right |

- A claim needs the check that decides it. "Nothing countable is wrong" needs the script's last totals. "Looks right", "same as the reference" and `대조 완료` need a render made after the last fix. "Everything required is drawn" and 「넘겨도 됨」 need the table.
- A script that prints 0, coordinates that pass and CSS that reads well are not a render. Without one, do not write 「문제없다」, 「똑같다」 or 「보기 좋아졌다」: say what was checked by reading and what was not seen.

### Borrow, do not invent

- A value, a label, a line of copy and an image each come from a named source: the mockup, the product's design system, a neighbouring screen, the reference screen, the requirements document, what the user gave. The task file gives the order, and the fallback for a build that has none of them.
- What has no source is not filled with a likely value. Find the source or ask; with no answer, leave it visibly open (「정해지지 않음」, "not decided", in a guide slot; a gray slot tagged `자리 표시` on a ported screen) and list it in the report with every assumed dimension and example value.

### States that get forgotten

The first frame gets drawn and these get left out: waiting for a response, failure, empty, the longest text and the most items, the system font size enlarged. Building draws them, with the other states in `references/build-rules.md` section 3. Coverage checks that each has a screen, with the full list in `references/missing-states.md`.

### Fix, or report

- Fix in place only what is wrong, then run the same check again. The task file says how far the second check reaches: the siblings made by the same cause or rule, or only the screens that were fixed. A check made before the last fix does not count.
- What needs a design decision, such as a new state screen or a layout change, is shown or reported, not done silently.
- Do not add areas or decoration nobody asked for.

### Ready to hand over

The agent gives the verdict and a person decides what goes out. A PR goes up after the reviewer has seen the screens and approved; otherwise the code reviewer meets screens nobody settled. Post a review request only when the user says to; with no answer, say that you are waiting and stop. Asked whether the work can go, answer with the verdict: yes, or not yet and what has to change first.

### A defect that returns becomes a rule

Fixing the instance is not the end when the same defect can come back: change what the next run reads.

| What happened | Where the rule goes |
|---|---|
| a person pointed at a defect that reading source text can catch | a proposed rule for `scripts/static_check.py` (`references/causes.md`) |
| in a check of rendered output, an incident was caught, or the user settled a point or hand-edited the output | the instruction file of the project that does the work (`references/rendered-output.md`, "Rules that accumulate") |
| an artifact made from a guide was flagged | the guide slot that was empty or vague, before the artifact is fixed (`references/design-guide.md`) |

In any of these files, one rule lives in one place: replace the old text instead of keeping it beside the new one. When two rules can pull against each other, write which one wins. If nobody has decided that, pick the winner, write it in and tell the user it was your choice; when they asked you not to add rules, list it for them to decide instead.

### When sources disagree

1. What the user said about the product.
2. The product's design principles and design system. A system already in the project wins over a guide's bundled CSS and over this skill's fallback values.
3. The values in this skill.

For how an existing screen looks, the screen that ships wins over any written description of it. Follow the screen and report that they differ and that the document needs correcting.

## Inputs, language, report

| Task | Needed before starting |
|---|---|
| Build | the request; the mockup, design system documents and neighbouring screens' code, where they exist |
| Rendered output | the output, and its reference: the structure decided before drawing, the master image or the live screen |
| Coverage | the requirements document (plan, PRD, issue body); the finished screens (mockups, screenshots, screen code) with their annotations |
| Guide | the brand's values (colors, fonts, spacing, logo assets and where they are; the CSS or token file if one exists); the kinds of output the guide covers; agent outputs the user disliked; whether the target project already has a design system |

Ask only for an input that is missing or when the answer changes the plan, and give the options to pick from. When nobody answers: in a build, a design choice goes ahead with the stated recommendation; an unknown value stays marked open; anything that goes out to other people waits. Say in the report what was decided without an answer.

Write the output in the language of the request, Korean by default. The coverage table keeps its Korean column names and verdict values in any language, because `scripts/check_table.py` parses them. The other fixed words in these files, such as rule ids and verdict labels, are for your own work; in what the user reads, say the same thing in plain words.

Report in the order the task file gives. Whatever the order, the report gives the verdict, what was seen, what was only read and what was not checked, what was assumed, left as a placeholder or filled with example values, and what is left for a person to decide.
