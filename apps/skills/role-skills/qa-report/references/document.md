# The QA document: fill, update, publish

Copy `report-template.html` and fill it in. Keep its structure: `scripts/check_report.py` reads the classes and the `data-` attributes. Each `{…}` slot holds a Korean hint of what goes there. Replace every slot. Two hints end in 「없으면 … 지운다」 (if there is none, delete this): delete that element when you have nothing to put in it. The template's HTML comments say in Korean what this file says.

## Top

- The title is the feature's name followed by `QA`. Under it comes one line 「최근 갱신: YYYY-MM-DD HH:mm」 (last updated), then one line with the tested version, device, account and date.
- `data-mode` on `<body>` is `spec` for spec-compare QA and `simple` for simple QA. The check script decides from it which verdicts are allowed.

## 「QA 하는 법」 (how to repeat this QA)

It comes first because the first thing a recipient does is open the feature themselves. Write it so that someone holding only this document can do the same.

- 「준비물」 (what you need): the app and build; the account and data to log in with, and what happens with another account; what interferes when two people test at once, and whom to tell beforehand.
- 「화면 열기」 (opening the screen): a button that opens it, a 「링크 복사」 (copy link) button, and the raw link. The raw link goes in a code box, because spread through a paragraph it cannot be read on a phone. For a screen that is opened on a phone, add a QR image. What goes wrong when someone enters another way goes in the caution box (`.note`). If cases open different screens, put the same group inside each case.
- 「처음 상태로 되돌리기」 (resetting to the initial state): a short list of actions and no background. Commands go in a code box, and the place where something is cleared on screen takes one line. The last item, 「이번 QA 의 시작과 끝」, is the record that SKILL.md step 8 asks for.

## Summary

- A count cell holds the number of verdict cards with that verdict. In spec-compare QA the cells together equal the number of spec items.
- Write no one-line summary sentence; it repeats the cells. Add only what the numbers cannot say: under each non-zero cell except `통과`, the case names in one or two words (the cell's `<small>`).
- 「명세 출처」 (spec sources) is a list with one line per source: the name as a link, what you read in it, the date. One small-print line under the list states the rule by which sources were chosen.
- Simple QA: change the cells to `문제 있음`, `확인 전`, `통과` and delete the spec-source block (the element with id `spec-sources`).

## Cases

The cases are the body of the document. One case gathers every spec item it checked. A document split into a spec comparison and a list of QA results makes people read each item twice, and the two verdicts drift apart.

- The case title carries a verdict badge: the heaviest verdict among the case's cards, in the weight order of SKILL.md step 5. Heavier cases come first, because a decision that sits among passed items gets made late.
- Opened, a case shows the screen and the flow first: 「준비」 (setup), 「해 보기」 (steps), 「기대 결과」 (expected result), 「실제 결과」 (actual result) and the captures. Readers look first for how it was tried and how it looked. The expected result is what the spec says in spec-compare QA. In simple QA it is the behavior the PR says it changes, or the behavior that used to work. In a document built from a test-case sheet it is the sheet's expected result.
- The verdict cards sit at the bottom of the case. A card shows only the S number, the verdict and `실제` in one or two sentences. The spec wording and the detailed evidence go into the card's collapsible 「명세와 근거」 (spec and evidence).
- A spec item (S number) belongs to exactly one case. An item whose spec is still undecided, so that there is no screen to check, also gets a short case.
- Simple QA: one card per case, with no `data-spec`, no S number and no collapsible.
- Each card has the lines its verdict needs (SKILL.md step 5), each a `<p class="line">` with the label in `<span class="k">`.
- Behavior the spec does not mention goes into that case's verdict block as a 「명세 없음」 line. It is not a card and is not counted.

The 「명세 없음」 line, with what you saw in place of `(본 동작)`:

```html
<p class="line"><span class="k">명세 없음</span><span class="v">(본 동작). 현재 동작 유지</span></p>
```

## Readability

- Cut the text. `실제` on a card is one or two sentences, and a case's actual result is one or two lines. Give measured values and times only where they are needed.
- Turn a table with many narrow columns into cards. The document is mostly read on a phone, and a narrow table cannot be read there. A badge must not wrap, even next to a long Latin identifier.
- No horizontal scroll at phone width (360px). Keep space above and below each block; a cramped page goes unread whatever it says.
- Do not stack photos in one cell; that breaks the flow of the case. Several photos go in a gallery (three columns, two on a phone) with short captions, and the rest are folded away. In the template, take the `figure` out of `.flow` and list the figures in a `<div class="gallery">` below it.
- Write visible text directly in the HTML. Give sections and cards ids made from their content and keep those ids when you edit, so that comments attached to the document stay in place.
- An app string with literal braces, such as `{이름}`, goes inside `<code>`. The check script takes a `{…}` that contains Hangul outside `<code>` for an unfilled slot.
- Use plain words. Do not leave a bare abbreviation or hash; link it.
- Link the source of every condition. Nobody knows who decided a condition without a source, and it hardens in a form the planner did not intend.

## From a test-case sheet

When asked to turn a sheet run (`references/case-sheet.md`) into a QA document, write a simple-QA document with its three verdicts. One row is one case, and the case's steps and expected result are the sheet's.

| Sheet value | Verdict | Card lines |
|---|---|---|
| `Pass` | `통과` | `실제`: what you confirmed |
| `Fail` | `문제 있음` | `실제` from the note's `실제:` line; `근거` from its `재현:` and `증거:` lines; `담당` is not in the note, so fill it in now |
| `Skip`, `Retest` | `확인 전` | `이유`: the sheet value (`Skip` or `Retest`) and the first line of the note; `확인할 사람` is not in the note, so fill it in now |
| blank (in scope but never reached) | `확인 전` | fill in `이유` and `확인할 사람` |

- The counts have to match the sheet's tally: `문제 있음` equals the `Fail` rows, `통과` the `Pass` rows, `확인 전` the `Skip`, `Retest` and blank rows together.
- A row listed under 「확인 필요」 (needs confirmation) or 「확인 범위 제한」 (limited coverage) in the run report keeps its verdict and its count. Add one line to its card, labeled 「확인 필요」 or 「확인 범위」, and carry the content over.
- A simple-QA document does not use the word 「명세」, and the check script reports it anywhere in the visible text. Write 「기준 문서」 (reference document) or the like.
- If a spec was handed over as well and you are writing a spec-compare document, do not map values with this table. A sheet value was judged against the sheet's expected result; judge each item again against the spec (SKILL.md step 5).

## Updating an existing document

When to update, and the rule that the whole document moves to the current build, are in SKILL.md step 7.

1. Read the current body first and edit on top of it, in the form it already has. Set 「테스트한 버전」 (tested version) again from the latest commit, the lower package version and the server's deployment state, and mark there, apart, what is not deployed yet as 「배포 전」 (not deployed yet).
2. Compare with the latest spec, code, PR body and commit log, and bring behavior that was removed, changed or added into the items.
3. Delete verdicts given on the old build, or set them apart as 「이전 빌드」 (previous build). A verdict that a later change contradicts, such as a `통과` on behavior whose code was removed, goes to `확인 전` now, with that change as the reason: until the re-run it is read as current. Check again on the current build every item that changed and every item that was checked only on the old build.
4. The document shows an update in two ways only: the 「최근 갱신」 line, and an 「업데이트」 badge (`<span class="upd">업데이트</span>`) on the title of each case and card that changed in this update. What changed and why (the commit, PR or annotation behind it) goes in your report message. A long change description only makes the document longer and less read, and a separate list of the changes not deployed yet is development tracking, not QA.

## Publishing

- The requester decides where the document goes. If they did not say, hand it over as a file and ask where to put it. With many images, upload the document together with its image folder and leave out files the document does not use; the check script reports them. Edit on top of the latest published body, so that you do not overwrite someone else's edits.
- After uploading, open the real page and check that no image is broken and that the new content shows. A successful upload response and a changed page are different things (cache, overwrite). Do not say it is published before you have looked.
- Capture the page at a wide width and at phone width (360px) with every case opened, and look at the captures yourself: no title or text touching the edge of a card, no white screenshot melting into the background without a border, nothing overlapping or cut off. The check script cannot see any of this.
- If you retook captures, leave one line that says when and on which version.
