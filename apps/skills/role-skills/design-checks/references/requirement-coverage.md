# Requirement coverage before handoff

Catch what a line-by-line match of document and screens reveals, before a reviewer sends the work back. Scanning the screens while recalling the document misses one condition or one line of copy, so start from each line of the document and look for its screen.

## 1. Build the coverage table (`대응표`)

Split the document into requirement items, one per bullet, per table row and per condition line, and number them.

- A struck-through line, a line left as TBD and a decision made in a comment are items too. They show whether a removed requirement is still on a screen, and whether a screen settled something the document left open.
- A capture of an earlier mockup and a designer's memo are not requirements, even inside the document.

```markdown
| # | 요구사항 (원문) | 화면 | 요소 | 판정 | 비고 |
|---|---|---|---|---|---|
| 1 | "가격 알림은 항공편 하나에 한 번만 켤 수 있다" | 항공편 상세 | 알림 버튼, 노출 주석 | 있음 | |
| 2 | "알림을 켜면 '가격이 내려가면 알려 드릴게요' 를 보여 준다" | 켠 직후 | 스낵바 | 다르게 그림 | 스낵바 문구가 '알림을 켰어요' 다 |
| 3 | "알림을 켠 횟수를 기록한다" | | | 화면 없음 | 로깅이라 화면에 드러나지 않는다 |
| 4 | "출발 24시간 전부터는 알림을 켤 수 없다" | | | 빠짐 | |
```

The columns are requirement (original text), screen, element, verdict, note. The verdict is one of four values.

| Verdict | Meaning |
|---|---|
| `있음` | a screen or an annotation shows the requirement |
| `다르게 그림` | it is shown, but a value, condition or copy differs from the document. The note says what differs |
| `화면 없음` | the item does not appear on a screen: logging, an experiment condition, server behavior. The note says why |
| `빠짐` | it has to appear on a screen and is on none |

- Copy the original text into the quotation marks as it is, neither shortened nor tidied. A shortened quote hides a dropped condition.
- A struck-through line that a screen still draws, and a TBD line that a screen has settled by itself, are `다르게 그림`. When no screen shows them they are `화면 없음`, with that as the reason.
- One `빠짐` row is enough to hold the handoff.

Save the document and the table as text files and run:

```bash
python3 scripts/check_table.py <requirements file> <coverage table file>
```

- `표 오류` (table error): a quote that is not in the document (shortened or reworded), a verdict outside the four values, an empty note on `다르게 그림` or `화면 없음`, an empty screen on `있음` or `다르게 그림`, a repeated number. Bring it to 0.
- `볼 것` (look): a line of the document that no row quotes. If it is a requirement, add a row. If it is background or a memo, leave it.
- The script compares text after dropping Markdown marks and spacing differences. Quote a table row of the document with its cells joined by `\|`; a bare `|` would split the quote into two cells.
- It prints the count per verdict, each finding, the numbers of the `빠짐` rows and a last line `표 오류 N건, 볼 것 N건`, and exits 1 when a `표 오류` exists. It takes exactly two paths and has no `--help`: any other call prints the usage and exits 2.
- It cannot tell whether a verdict is right. When it cannot be run, hold each quote against the document line by line yourself.

## 2. Find the missing states

Take the list in `references/missing-states.md`. Drop the items that do not fit this feature, each with one line of reason, and for every item left see whether a screen draws that state. Do not draw a missing state: report it. How a new state screen looks is a design decision.

## 3. Find where screens disagree with each other and with their annotations

From every state screen, pull the position, size and copy of the elements that share a name, set them side by side and read only the values that differ.

1. The same element has the same position, size and copy on every state screen. A 1px difference between elements that sit side by side counts.
2. Elements that are not supposed to move when the state changes (header, tabs, the options not chosen) do not move.
3. Example values (name, date, amount) are the same on every screen.
4. One action has one name across button, sheet title, snackbar and annotation. A concept the document names uses the document's term.
5. The values, copy and conditions written in an annotation equal the screen, and the annotation points at the right element.
6. Each flow arrow starts and ends on screens that fit the order of states, and its label is the user's real action (select, swipe, close, time passing). An arrow does not run over text or buttons inside a screen.
7. No default text of a component (`Title`, `Label`, `텍스트`) is left.

A change written in an annotation, such as the highlight on the chosen item or an expanded sheet, is intended. A value that changed with no annotation is set back to the value on the previous state screen.

## 4. Fix or report

| Kind | Examples | What to do |
|---|---|---|
| One right answer | a value that differs between screens, wording used inconsistently, copy that differs from the document's copy, an error in an annotation, a wrong arrow connection, leftover default text, clipped or overlapping text | fix it now and check that screen again |
| Needs judgment | a new state screen, a layout change, a place that looks drawn differently from the document for a reason, the number and wording of options | do not fix; put it in the report |

After fixing, repeat step 3 on the fixed screens only and judge the fixed rows again. If the same defect comes back, do not fix it a second time: report it as needing judgment. A defect that returns after one fix did not have one answer.

If you cannot edit the screens, write for each one-answer item where to fix and to what value, hand that over, and count the item as not fixed. Every `다르게 그림` row ends either fixed and judged again, or counted below.

## 5. Report

Use this order and nothing else above the table.

1. First line: 「넘겨도 됨」 (ready to hand over) or 「고칠 것 N개 남음」 (N things left to fix). N is the `빠짐` rows, the missing states, the items needing judgment and the items not fixed, added up. Only N = 0 gives 「넘겨도 됨」.
2. What was fixed on the spot, one line per screen: 「완료 화면: 스낵바 문구를 문서의 문구로 맞췄다」
3. Missing states and items needing judgment, most important first, with one line of reason each.
4. The `빠짐` rows: number and original text.

Attach the whole coverage table below the report, and under it the lines every report carries (`SKILL.md`). Say that the work is ready for a person only after 「넘겨도 됨」.
