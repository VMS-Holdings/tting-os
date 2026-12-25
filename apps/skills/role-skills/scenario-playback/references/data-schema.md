# Data format

The one JSON file that `scripts/build.py` reads. `references/example.json` is a filled-in example. A key that is not listed here is a build error.

- In text cells only `` `code` `` and `**bold**` are read as markup. HTML tags come out as typed. `\n` breaks the line.
- Names take no markup: the signs come out as typed, and neither the build nor `?check` notices. These are the page `title`, `eyebrow`, `timeNote`, `tab`, `mark`, the names of groups, channels and state rows, the meanings in `legend`, and a screen's `label`, `source`, `captured` and `estimated`.
- A value the page shows is a string even when it is a number: `"value": "2"`, `"initial": "0회"`. The only numbers are `t`, `end`, `shift`, `for`, `height` and `selected`.

## Top level

| Key | Required | Content |
|---|---|---|
| `mode` | yes | `"fast"` or `"full"` |
| `title` | yes | Page title |
| `eyebrow` | | One line above the title: what this is a demo of |
| `lead` | | Two or three sentences below the title |
| `assumptions` | | List of short strings that state the premises, e.g. `["월 9,900원", "API 이름은 (가칭)"]` |
| `timeNote` | | What the times are measured from, e.g. `"해지하기를 누른 순간이 t = 0"` |
| `legend` | | What each color means. See "Colors" |
| `channels` | yes | Names of the timeline channels, e.g. `["사용자", "화면", "서버", "알림"]` |
| `state` | | Rows of the state table |
| `screens` | yes | Screens |
| `shared` | | Step sequences that several scenarios use |
| `groups` | yes | Names of the scenario groups, in the order they are shown |
| `scenarios` | yes | Scenarios |
| `decisions` | | Things still to decide. Shown at the bottom of the page |
| `sources` | | Evidence list. Shown at the bottom of the page |
| `sourceBase` | | Address put in front of a screen's `source` when that is a file path |
| `footnote` | | Text added after the footer |

## Screens

```json
"screens": {
  "confirm": {
    "label": "해지 확인",
    "source": "해지 정책 초안 2절",
    "bar": {"title": "해지 확인", "left": "back"},
    "body": [
      {"type": "title", "text": "1월 12일에 해지돼요"},
      {"type": "list", "items": [{"title": "환불 금액", "value": "없음"}]}
    ],
    "actions": [{"label": "해지 확정", "id": "confirm"}, {"label": "계속 이용하기", "id": "stay", "style": "plain"}]
  }
}
```

The name of a screen (`confirm`) is its id: letters, digits and `_ : . -`.

| Key | Content |
|---|---|
| `label` | Required. The name shown under the phone and in the 「화면 근거」 (screen evidence) table |
| `source` | What the screen was drawn from. A string or a list of strings: a section of a document, or a file path such as `src/Cancel.tsx#L20-L48` |
| `captured` | Where and when the real screen was checked, e.g. `"시험 서버 12월 20일"` |
| `estimated` | `true` for a screen drawn without seeing it: the badge 「추정 화면」 is put on the phone. A string becomes the badge text instead |
| `extends` | Id of another screen to start from. The keys written here replace the base's, the rest is inherited |
| `bar` | Title bar. A string (the title) or `{"title", "left"}`, where `left` is `"back"` (‹) or `"close"` (✕). Without `bar` there is no title bar |
| `body` | List of parts |
| `actions` | List of buttons fixed at the bottom |

- A variant made with `extends` counts as the same screen as its base. Going between a base and its variant, or between variants of one base, swaps the content with no slide-in. Use it when only the chosen item or a value differs: a screen made separately slides in as a new screen although only the content changed.
- To drop an inherited value, write an empty one on that key: `[]` for `source`, `body` and `actions`, `null` for `bar` and `captured`, `false` for `estimated`.
- The 「화면 근거」 table merges screens whose `label`, `source`, `captured` and `estimated` are all the same into one row. Give a variant its own `label` when it has to show separately.
- The inside of the phone is 320 × 652px and the body is 288px wide. A long body is cut off at the bottom. The build cannot see that; the page's `?check` finds it.
- The phone is drawn on a light background whatever the page theme is.
- A screen that no scenario shows is a build warning, unless another screen extends it. Delete screens left over from the example.

### Parts

| `type` | Required | Optional | What it draws |
|---|---|---|---|
| `title` | `text` | | Large heading |
| `text` | `text` | `small` | Body text. `small: true` makes it small print |
| `list` | `items` | | Rows. An item is a string or `{"title", "sub", "value", "badge", "tone", "id"}` with `title` required; `tone` colors the badge |
| `notice` | `text` | `tone`, `id` | Notice box |
| `field` | `label` | `value`, `placeholder`, `error`, `id` | Input field. `error` adds a red border and the error text |
| `choice` | `items` | `label`, `selected` | Pick-one list. An item is a string or `{"label", "id"}`. `selected` is the index of the chosen item, from 0 |
| `button` | `label` | `id`, `style` | Small button inside the body |
| `box` | | `text`, `height` | Grey box standing in for an image or long content. `height` in px, 72 when omitted. When the body is full the box is drawn lower than that, and `?check` does not report it |
| `loading` | | `text` | Spinner in the middle |
| `html` | `html` | | A fragment the parts above cannot make. The HTML goes in as written |

- A button in `actions` and in the `buttons` of a dialog or sheet is a string (the label) or `{"label", "id", "style"}`. The `button` part takes the same three keys. `style` is `primary` (filled, the default), `plain` (outline only) or `off` (looks disabled).
- Give an `id` only to what a step taps. Letters, digits and `_ : . -`. The same id twice on one screen is an error. `bar.left` is its own id: `back` or `close`.
- Nothing inside an `html` part can be tapped: the build does not read ids in it.
- Colors in an `html` part come from the phone's variables: `var(--p-ink)` text, `var(--p-muted)` muted text, `var(--p-line)` lines, `var(--p-fill)` fill, `var(--p-dark)` dark surface. A new color value gets mixed up with the page's colors and their meanings.

## State table

```json
"state": [
  {"key": "구독 상태", "initial": "이용 중"},
  {"key": "환불", "initial": "—"}
]
```

A value is a string or `{"text", "tone", "key", "note"}`. `note` is small print under the value, `key: true` puts ◆ in front, `tone` is a color. Without `initial` the value is `—`. A step's `set` takes values of the same shape, under names spelled exactly as in `state`.

## Scenarios

| Key | Required | Content |
|---|---|---|
| `id` | yes | Letters, digits, `_ -`. It is appended to the page address |
| `group` | yes | A name from `groups` |
| `kind` | | Color of the dot in the scenario list. Without it the dot is grey, and `legend` cannot give grey a meaning |
| `tab` | | Short name in the list. Without it the id is shown |
| `title` | yes | The conclusion in one sentence |
| `text` | | One or two sentences that back the conclusion |
| `verdict` | | List of result chips, each `[color, text]`, with `null` for no color: `[["ok", "바로 해지"], [null, "전액 환불"]]` |
| `end` | | End time in seconds. Without it, 1.5 seconds after the last step |
| `steps` | yes | List of steps |

## Steps

A step holds only what changes at time `t`. What it does not mention stays as the earlier steps left it.

```json
{"t": 4.6, "tap": "confirm", "mark": "해지 확정", "say": {"ch": "사용자", "text": "**해지 확정** 누름"}},
{"t": 4.8, "say": {"ch": "서버", "text": "`POST /cancel` (가칭) → 200"}, "set": {"해지 요청": "200 성공"}},
{"t": 5.1, "screen": "done", "nav": "push", "toast": "해지됐어요",
 "set": {"구독 상태": {"text": "해지됨", "tone": "ok"}, "환불": {"text": "9,900원 전액", "key": true}}}
```

| Key | Content |
|---|---|
| `t` | Required. Time in seconds. May be negative |
| `screen` | Id of the screen to change to |
| `nav` | Only together with `screen`. `"push"`: the new screen slides in from the right. `"pop"`: back to the previous screen. Without it the screen fades over |
| `tap` | Id of the part that is tapped. It is outlined for 0.5 seconds |
| `dialog` | Window in the middle. `{"title", "text", "buttons"}`, `title` required. Without `buttons` it gets one 「확인」 button, which has no id; a button that a step taps is written out with an `id`. `null` closes the dialog |
| `sheet` | Window that comes up from the bottom. `{"title", "text", "items", "buttons"}`, `title` required. An item is a string or `{"label", "id"}`. `null` closes the sheet |
| `toast` | Message that shows briefly. A string or `{"text", "tone", "for"}`. It goes away after 2.4 seconds, or after `for` seconds |
| `set` | Changes values of the state table: `{"<row name>": <value>}` |
| `say` | Line for the timeline. One `{"ch", "text", "tone", "key"}` or a list of them. `ch` is a name from `channels` |
| `mark` | Puts a named tick on the time bar |

- The earliest step needs a `screen`. Without one the phone starts empty, and the build stops.
- A tap and its result are two steps: the tap, then 0.3 to 0.5 seconds later the screen change, or the dialog or sheet that opens or closes. The build looks a `tap` id up in what is on top at that moment: the dialog if one is up, else the sheet, else the screen. Within one step the screen change and the opening or closing of a window are applied first, so a tap written in the same step as its result is looked up in the result.
- Leave more than 0.4 seconds between two steps that each change to a different screen. The change animates for 0.3 seconds and the build warns below 0.4; through rounding it can warn at exactly 0.4.
- Steps with the same `t` are applied in the order written, and the page's 「이전 단계」「다음 단계」 buttons count them as one step.
- Steps are put back in order of `t`. The build warns when the steps written directly in a scenario are out of time order. Steps pulled in with `use` may stand before or after steps of other times.

### Shared steps

```json
"shared": {
  "open": [
    {"t": -1.2, "screen": "manage", "say": {"ch": "화면", "text": "구독 관리 화면"}},
    {"t": 0, "tap": "cancel", "mark": "해지하기", "say": {"ch": "사용자", "text": "**해지하기** 누름"}},
    {"t": 0.4, "screen": "reason", "nav": "push"}
  ]
}
```

`{"use": "open"}` inside a scenario's `steps` unfolds at that place. `{"use": "open", "shift": 2}` moves its times by that many seconds.

## Colors

A color is one of five names: `ok` (green), `warn` (yellow), `fail` (red), `info` (blue), `alt` (purple).

```json
"legend": {"ok": "해지된다", "warn": "구독이 이어진다", "fail": "실패", "alt": "비교안"}
```

- The page shows color in a scenario's `kind` and `verdict`, in the `tone` of a state value and in the `tone` of a `say` line. Every color used there needs one meaning in `legend`, or the build warns. `fail` is entered as 「실패」 without being listed.
- The build also warns when one color has two meanings or one meaning has two colors.
- `key: true` on a state value or a `say` line puts ◆ in front, and the legend then shows 「이 시나리오에서 볼 것」 ("what to watch in this scenario").
- A `tone` inside the phone (`notice`, the `badge` of a `list` item, `toast`) imitates the product screen and is not checked against `legend`. Readers still take it to mean the same, so do not put a color there that contradicts `legend`.

## Decisions and evidence

```json
"decisions": [{"title": "이용 기록이 있을 때 쓰지 않은 날만큼 환불할 것인가", "text": "지금 안은 환불하지 않는다.", "go": "alt-prorate"}],
"sources": [{"label": "해지 정책 초안", "url": "https://example.com/policy/cancel", "note": "환불 기준은 2절"}],
"sourceBase": "https://example.com/repo/blob/3f2a91c/"
```

- A `decisions` item is `{"title", "text", "go"}`, `title` required. `go` holds a scenario id and adds a button that plays that scenario. The items appear under 「정해야 할 것」.
- A `sources` item is a string or `{"label", "url", "note"}`. The items appear under 「근거」.
- With `sourceBase` set, a screen `source` without whitespace is taken for a file path and linked to `sourceBase` plus the path. An address that points at a branch lets line numbers drift when the code changes. The build warns about `main`, `master`, `develop` and `trunk` only.
- The footer reads 「화면은 목업이다. 시간은 흐름을 보여 주려고 넣은 예시값이다.」 ("The screens are mockups. The times are example values that show the flow."). When 「(가칭)」 occurs anywhere in the data, a sentence explaining it follows. `footnote` comes after that.

## What the build prints

A line starts with `오류` (error: no file is written), `경고` (warning: the file is written; fix it anyway) or `알림` (note: nothing to fix). A summary line counts the errors and warnings: `시나리오 5개, 화면 10개, 오류 0, 경고 0`. When a file was written, a line `만듦` (made) with its path and size follows.

| Message | Cause | Fix |
|---|---|---|
| 「그 순간의 화면(…)에 없는 id 를 눌렀다」 | The part has no `id`, the tap and its result are in one step, or the target is inside an `html` part | Give the part an `id`. Put the tap in a step of its own before the result |
| 「떠 있는 dialog 에 없는 id 를 눌렀다」 (or `sheet`) | A part of the screen underneath was tapped while the window is up, the window opens in the step of the tap, or the tapped button has no `id` | Tap a button of the window that has an `id`, or close the window first |
| 「nav 는 screen 을 바꾸는 단계에서만 쓰인다」 | `nav` on a step that does not change the screen | Move it to the step that changes the screen |
| 「set: 모르는 키」 | The name of a state row differs from `state` | Match the spelling |
| 「legend 에 뜻이 없는 색을 썼다」 | The color has no meaning yet | Give it one in `legend`, or take the color out |
| 「channels 에 없는 채널이다」 | A channel was written under a second name | Use the name in `channels` |
| 「글이 있어야 한다」, 「{ } 로 감싼 객체여야 한다」 | A number, or nothing, where text belongs | Write a string |
| 「앞 화면이 바뀐 지 …초 만에 또 바뀐다」 | Two screen changes too close together | Leave more than 0.4 seconds |
| 「어느 시나리오에도 쓰이지 않는다」 | A screen or a shared sequence that nothing uses | Delete it |
| 「full 모드: 화면 … 에 source 도 estimated 도 없다」 | The screen has no evidence | Write `source` or mark it `estimated` |
| 「captured 와 estimated 를 함께 적었다」 | The estimate mark was left after the real screen was checked | Remove `estimated` |
| 「sourceBase 가 브랜치를 가리킨다」 | Line numbers drift when the code changes | Pin the address to a commit |

## Page addresses

| Appended to the address | What it does |
|---|---|
| `#<scenario id>` | Opens that scenario |
| `#<scenario id>@<seconds>` | Opens that scenario stopped at that time. Decimals are allowed |
| `?theme=dark`, `?theme=light` | Fixes the theme. Without it the page follows the viewer's setting |
| `?check` | Goes through every step of every scenario, finds what overflows the phone screen or the page, and writes it at the very end of the document |

Combined, the `?` part comes first: `page.html?theme=dark&check#refund-now@3`. On the page, Space plays and pauses, and ← → move between steps.
