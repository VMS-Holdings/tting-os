# Review screen

One HTML file on which a person goes through items one at a time and judges them with shortcut keys. It opens in a browser by itself and uses no other file and no network. Choosing the items to review and counting the result happen outside the screen.

## Building it

1. Write the spec JSON.
2. Run `python3 scripts/make_review.py <spec.json> [-o review.html] [--shuffle <N>]`. Without `-o` the page is written as `review.html` next to the spec. `--shuffle` takes an integer; the same integer gives the same order.
3. Tell the person the file path and the keys, then stop.
4. Take the result JSON the person downloaded or copied, and count it.

If the spec has something to fix, the script builds no page and lists the places (`스펙을 고친다 (N곳). 화면은 만들지 않았다.`). Fix the spec, not the script. In the scripts' messages an item is `항목`, a verdict `판정`, a flag `표시` and the typed answer `정답`.

## Spec

```json
{
  "title": "여행 문의 분류 검수 3회차",
  "storage_key": "travel-intent-review-3",
  "guide": "문의가 상담원에게 무엇을 요구하는지로 고른다.",
  "verdicts": [
    {"value": "primary_correct", "label": "주 모델 정답"},
    {"value": "eval_correct", "label": "견줄 모델 정답"},
    {"value": "both_wrong", "label": "둘 다 오답", "needs_answer": true},
    {"value": "definition_unclear", "label": "정의 모호"}
  ],
  "answers": ["환불", "일정 변경", "새 예약", "결제 오류"],
  "flags": [{"field": "uncertain", "label": "판정이 애매함"}],
  "items": [
    {
      "id": "q-1042",
      "fields": [
        {"label": "문의", "value": "날짜를 바꾸려다 안 돼서요, 환불해 주세요"},
        {"label": "주 모델", "value": "일정 변경"},
        {"label": "견줄 모델", "value": "환불 / 환불 / 환불"}
      ],
      "link": "https://example.com/inquiries/q-1042",
      "badge": "만장일치 반대",
      "export": {"sampling": "disagreement_mined", "primary": "일정 변경"}
    }
  ]
}
```

| Key | Required | Meaning |
|---|---|---|
| `title` | yes | Title of the screen |
| `storage_key` | yes | Key under which verdicts are saved in the browser while the review is under way. Give every review round a different value: a reused value mixes in the verdicts of the earlier round |
| `guide` | | The criterion shown at the top of the screen |
| `verdicts` | yes | 1 to 9 verdict options. `value` goes into the result, `label` is the text on screen. A verdict with `needs_answer` opens the answer field and counts as done only once an answer is typed |
| `answers` | | Autocomplete list for the answer field. A value outside the list can still be typed. Allowed only when some verdict has `needs_answer` |
| `flags` | | Marks switched on and off apart from the verdict. Up to 4 |
| `items[].id` | yes | Key under which the verdict is saved. Repeated ids would overwrite each other, so the script refuses to build |
| `items[].fields` | yes | What the screen shows: `label` and `value` |
| `items[].link` | | An http or https address that opens the original in a new tab |
| `items[].badge` | | A short mark next to the item number |
| `items[].export` | | Values not shown on screen and carried unchanged into the result |

## Keys

| Key | Action |
|---|---|
| 1 to 9 | Give the verdict and move to the next item. For a verdict that takes an answer, the cursor goes to the answer field and Enter confirms and moves on |
| J, K (→, ←) | Next item, previous item |
| N | Next unfinished item |
| G | Type a number and go to that item |
| U, I, O, P | Switch a flag on or off, in the order of `flags` |
| C | Go to the note field |
| Esc | Leave an input field |
| Backspace | Clear the verdict |
| Ctrl or ⌘ with Enter | Download the result JSON, named `<storage_key>.json`. In that name everything but Latin letters, digits, `.`, `_` and `-` turns into `_`, so a key in Korean gives `_.json` |

The `JSON 복사` button puts the result on the clipboard; where copying is blocked the JSON is shown at the bottom of the page. Every verdict is saved in the browser as it is given, so a window that was closed opens again at the first unfinished item.

## Designing a review

- More than 9 options are not cut down. Ask right or wrong, and switch on `needs_answer` for wrong so that the correct answer is picked from `answers`. Reviewers answer "the model was right" on most items, so this is the faster screen.
- For a review where the person labels first with the model output hidden, put the model label in `export`, not in `fields`.
- When the model label is hidden and the axis has more than 9 values, give the frequent values their own keys, put the rest behind one option with `needs_answer`, and count with `--correct-verdict` set to a value no option uses, so that the typed answer is compared. Counted the ordinary way, every item answered through that option scores as a disagreement.
- Put `sampling` in `export`. The count is split by it.
- If the items are ordered by size or score, mix them with `--shuffle`; left in order, reviewers look only at the front. The order is fixed inside the file, so reviewers can refer to an item by its number on screen.
- With several reviewers, do not divide the items: everyone reviews all of them. Only several verdicts on the same item show where opinions differ.
- Show labels by the names people read. Shown as ids, the reviewer has to translate each one in their head.
- A question that must not be skipped is asked through a verdict option or `needs_answer`. A line of text beside a flag gets passed over, so `flags` hold only extra marks.
- After drawing by stratum, check first whether an `id` repeats. Overlapping stratum conditions put the same item in two strata.
- One screen asks about one axis. Several axes get one screen each.
- The screen contains the original text. Before putting it anywhere that gives it a public address, check who can open it.

## Result

```json
{
  "title": "여행 문의 분류 검수 3회차", "storage_key": "travel-intent-review-3",
  "exported_at": "2026-12-23T02:10:00.000Z", "total": 120, "done": 118,
  "results": [
    {"seq": 1, "id": "q-1042", "verdict": "both_wrong", "verdict_label": "둘 다 오답", "answer": "환불",
     "flags": {"uncertain": false}, "note": "", "done": true,
     "export": {"sampling": "disagreement_mined", "primary": "일정 변경"}}
  ]
}
```

An item with `done` false was not judged, or lacks its answer. It stays out of the count.

Count agreement with the model label by script:

```bash
# the person picked the label: the verdict value is compared with the model label
python3 scripts/agreement.py <result.json> --model-field model_label --skip-flag uncertain
# the screen asked whether the model was right: name the value that means right
python3 scripts/agreement.py <result.json> --model-field primary --correct-verdict primary_correct \
  --skip-verdict definition_unclear --skip-flag uncertain
```

- `--model-field` is the key in `export` that holds the model label. With `--correct-verdict`, an item with that verdict counts as agreement; for any other verdict the person's label is its `answer`, or the verdict `value` when no answer was typed.
- What stays out of accuracy, such as the flag `판정이 애매함` and the verdict `정의 모호`, is named with `--skip-flag` and `--skip-verdict`. The first output line gives the number left out and why.
- The table has one row per sampling method (`--group-field`, default `sampling`) and no combined figure, followed by a cross table of model label against the person's label for each method.

## Changing the template

The page is `references/review-template.html`; the script plants the spec at `__SPEC__`. To change the screen, edit this template instead of writing a new page. The template already does the following. Keep each of them when editing.

- Shortcuts are read from `e.code`. Read from `e.key`, no shortcut works while a Korean input method is on.
- Enter in an input field checks `isComposing`. Enter during Hangul composition commits the character; unfiltered, the screen moves on as soon as the first character is typed.
- Esc leaves an input field. If focus stays in the note field, no verdict shortcut works.
- An item whose verdict takes an answer and has none counts as unfinished. Counted as done, rows with an empty answer get into the tally.
- When something more has to be answered after the verdict, the screen does not move on by itself. If it moved on at the first choice, the second question could not be answered.
- The text of an item is shown in full, never cut. Where the deciding evidence sits at the very end of the text, a clipped field lets the reviewer move on without knowing it was clipped.
- Storage access is wrapped in try/catch, and a failed render prints its reason on the page. A screen uploaded to a document tool runs in a sandboxed iframe, where touching `localStorage` throws; if that happens early in the render function the whole page stays blank. As a local file it works, so the fault is easily blamed on the upload. After uploading, open the page at that address to check.
