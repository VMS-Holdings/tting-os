# Missing-state list

Use only the items that fit the feature and leave one line of reason for each item you drop. For each item kept, the question is whether a screen draws that state. If none does, report it as a missing state under the item's Korean name.

| Item | What to check | A feature that may drop it |
|---|---|---|
| `항목이 가장 적을 때` (fewest items) | with the fewest options or list items, usually 2, card height and button position do not collapse | one with no options or list |
| `항목이 가장 많을 때` (most items) | at the maximum, everything fits inside the safe area; if it overflows, an annotation gives the rule for scrolling or wrapping | one with a fixed count. The count has to be written in an annotation |
| `긴 문구` (long copy) | one screen where a title, an option or a button label takes two lines. If text is truncated, an annotation says after how many characters | one whose copy is fixed and confirmed to fit one line |
| `대상의 종류가 바뀔 때` (kind of target changes) | if copy or icon depends on the kind of target (product category, membership grade, payment method and the like), one screen per kind | one that shows the same screen whatever the target |
| `선택을 바꾼 직후` (selection just changed) | after picking one and moving to another, the highlight moves and the earlier choice does not stay | one that submits as soon as something is picked |
| `취소한 직후` (just cancelled) | the screen right after closing the sheet or choosing undo: does it return to the screen the user was on, does anything that was shown stay | one with no way to cancel |
| `응답 대기` (waiting for a response) | how buttons and options look between submitting and the server's response | one with no server call |
| `실패` (failure) | the copy on a failed submit or a network error, and how to retry | one with no server call |
| `빈 상태` (empty) | zero items to show. Separate never having had any from having become zero by deletion | one with no list or data |
| `다시 돌아왔을 때` (coming back) | returning after skipping, or seeing the same screen again after finishing | one shown once and never again. The display rule has to be written in an annotation |
| `시스템 글자 크기 확대` (system font size enlarged) | on one duplicated screen with text at 130%, no copy is clipped and no button is pushed away | none |
| `색 모드` (color mode) | one screen per color mode the product supports. Where a light-mode component sits in a dark screen, check that the component has its mode set separately | a product with one color mode |

## How it is reported

List missing states most important first, with one line of reason each.

```markdown
1. 실패: 제출 버튼은 있는데 서버 오류 때의 화면이 없다. 사용자가 제출됐는지 알 수 없다
2. 긴 문구: 선택지 레이블이 두 줄이 되는 화면이 없다. 문서의 선택지 가운데 "가격이 너무 비싸 보여요" 가 한 줄을 넘는다
```

Order of importance: what blocks the user (`실패`, `응답 대기`), then what breaks the screen (`긴 문구`, `항목이 가장 많을 때`, `시스템 글자 크기 확대`), then the rest.
