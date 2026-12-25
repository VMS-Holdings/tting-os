# The document as JSON

You write the document's facts as one JSON file per language, `doc.json` (`doc.ko.json`, `doc.en.json` for two editions), in your work folder. `scripts/build.py doc.json --out <doc.html>` renders it into the page: every element, class, id, fixed label, count, and link is the script's job, so you never write HTML. What goes in each field, and what not to write, is [document.md](document.md); this file is only the shape. Start from [doc.skeleton.json](doc.skeleton.json).

The script refuses a file that does not fit this shape and names the field (`scenarios[0].cells[2].kind: expected one of same, add, del, mod, na`). It also computes what used to be written by hand, so those are not fields: the badge and its text, the warning label, the rollback class, the layer pills, the 「변경 없는 레이어」 section, the scenario picker and mini rails, each scenario's 「n/6 바뀜」, the three marked counts of the scope line, the 「나머지 n건」 counts, the panel and stage ids, and the link from the user-change card to the first scenario.

## Text

Every text field is one line of plain text in the output language, with three marks:

- `` `x` `` → code (identifiers, paths, `file:line`, commands, error text)
- `**x**` → bold
- `[text](#s2)` or `[text](https://…)` → a link

Anything else is shown as written: `<`, `&`, and quotes need no escaping, and a tag you type appears as text. A backslash keeps the next `` ` ``, `*`, `[`, `]`, or `\` as a plain character (``"missing field \\`list_id\\`"`` in JSON shows 「missing field \`list_id\`」 without code); code cannot hold a backtick. 「」 quotes stay as they are. The marks 「추정:」, 「확인하지 못함」, 「실물 없음」 are plain text; the script counts them for the scope line.

## Top level

A field this file marks optional, `or null`, or a list that may be empty can be left out; a left-out field counts as `null` (or `[]`, or `false` for a boolean). Every other field is required.

| Field | Type | Notes |
|---|---|---|
| `lang` | `"ko"` or `"en"` | Picks every fixed label. |
| `title` | text | The h1. |
| `key` | string, optional | Issue key; goes before the lead and into the page title. Left out when there is no PR. |
| `lead` | text | One or two sentences under the title. |
| `repos` | list of strings | The repo tags. |
| `prs` | integer | 「PR n건」. |
| `date` | `"YYYY-MM-DD"` | |
| `unchanged` | list of `{layer, text}` | One per unchanged layer, and one for compatibility when it has no section. `layer` is one of `data`, `api`, `behavior`, `screen`, `user`, `compat`; `text` is the evidence after 「변경 없음.」 (for `screen` with an unreachable branch, the whole line after the label, starting 「현재 데이터로는 변경 없음」). A layer not listed here is changed and its pill is on. |
| `summary` | object | Below. |
| `user_changes` | object | Below. |
| `scope` | `{rerun, fixed}` | Both integers after step 10, both `null` before it (「다시 돌리지 않음」). |
| `asks` | object | The three question cards, below. |
| `scenarios` | object | Below. |
| `base` | object | 「기준 커밋과 캡처 출처」, below. |
| `chain` | object | 「영향 경로」, below. |
| `sections` | list | Layer sections, in the order they appear (largest impact first). Below. |
| `compat` | object or `null` | 「호환성」. `null` only when the badge is `no` and no consumer has a row; then `unchanged` has the `compat` line. |
| `unintended` | list of text | 「의도 밖 변경」, one paragraph each; empty when there is none. |

## `summary`

| Field | Type | Notes |
|---|---|---|
| `phase` | `expand`, `migrate`, `contract`, `swap`, or `null` | Required when the `data` or `api` layer changed, `null` otherwise. |
| `downtime` | boolean | The 「중단 필요」 tag ([compatibility.md](compatibility.md), "Old server during the deploy"). Only with a badge of `ord` or `yes`. |
| `verdict` | text | |
| `warn` | text or `null` | The breakage warning's body. Required unless the badge is `no`, and `null` then. Its label comes from the badge. |
| `warn_label` | `order`, `stored`, or `null`, optional | Only with the badge `yes`: `order` is 「배포 순서」 (Rollout order, the default), `stored` is 「쌓인 데이터」 (Stored data). Use `stored` when `yes` comes from a 「배포 전에 쌓인 …」 row (jobs, messages, or rows written by the old version and read by the new one) and no rollout order prevents it. Other badges derive their label. |
| `data_warn` | text or `null` | 「기존 데이터」. |
| `rollback` | `{kind, text}` | `kind`: `ok` (되돌리기 가능), `no` (불가), `unverified` (확인하지 못함). |
| `ship` | text or `null` | The one-line 「배포」 when shipping is one step. Exactly one of `ship` and `order` is set. |
| `order` | object or `null` | `{rows, note}`. `rows`: two or more `{step, pr, commit, after}`; `pr` is text (`"[#12](https://…) 목록 API"`, `"작업 트리 커밋"`, ``"`REQUIRE_LIST` 켜기"``), `commit` is a sha, 「없음」, or 「커밋 전」 (a sha is shown as code), `after` is text. `note` is text or `null`. |

The badge is not a field. The script takes the worst `breaks` value of the compatibility rows (`yes` > `ord` > `upd` > `no`): a row's `breaks` is `yes`, `ord`, `upd`, `no`, `na` (해당 없음), or `unverified` (확인하지 못함), and an `unverified` row with `"counts_as": "yes"` (an outside consumer whose contract changed, [compatibility.md](compatibility.md), "Consumers you could not look at") counts as `yes` and makes the warning label 「리포 밖 호출처」. An `unverified` row without it is refused when the badge would be `no`. For `upd` the badge and warning label take the row's `until` (below).

## `user_changes`

`{rows, note}`. `rows`: one to six `[action, now, after]` text triples. `note`: the line on existing data; the script appends the link to the first scenario.

Nothing a user does changes: `{"none": "<evidence>"}` instead, shown as 「없음. <evidence>」 with the same link after it. An empty `rows` is refused.

## `asks`

| Card | Shape |
|---|---|
| `decide` | `{items}`: list of `{text, ev}`. The first three are shown; the fold holds each remaining item with its `ev` after it, then one line with the shown items' `ev` (「위 세 줄의 근거: …」). `ev` is text or `null`. Empty list: give `none` instead. |
| `read` | `{size: {files, add, del, new, new_lines}, files: [{path, why}], premises: [text], tests: text}`. `new_lines` is the line count of untracked files, or `null`. Up to three `files`. |
| `check` | `{items: [text], get: text, run: text, seed: text}`. The first three items are shown; the rest go in the fold after get, run, and seed. `run` is text like the others; put the commands in `` ` ``. |

Any card may instead be `{none: text}`, shown as 「없음. <text>」.

## `scenarios`

`{lead, items}`. Each item:

| Field | Type | Notes |
|---|---|---|
| `title` | text | Actor and one action. |
| `new` | text or `null` | Evidence that AS-IS could not do this; makes the scenario 신설. |
| `default` | 1–6 | The cell opened first. |
| `prs` | list of `{repo, n, title, time}` | The evidence row. Empty when it would repeat the summary. |
| `commits` | `{repo, base, head}` or `null` | |
| `cutover` | `{text, warned}` or `null` | `warned: false` with 「전환 없음. …」 text. |
| `timeline` | object or `null` | Two or more repos only: `{cols: [time], repos: [{name, role, cells: [pr number or null per col]}], gates: [{col, hard, text}], label}`. A gate is the vertical line before column `col` (2 or more): `hard` is an order that must be kept (thick), otherwise thin; `text` (or `null`) follows the fixed legend sentence. |
| `cells` | six objects | Below. Order is fixed: setup, request, response, screen, log, result. |
| `stages` | list | Screen stages, below. |

A cell:

| Field | Type | Notes |
|---|---|---|
| `name` | text or `null` | The domain name of the cell ([domains.md](domains.md)); `null` keeps the default (준비, 요청, 응답, 화면, 로그, 결과). The skeleton name is added by the script. |
| `kind` | `same`, `add`, `del`, `mod`, `na` | `na` is 해당 없음 and counts as unchanged. |
| `a`, `b` | text | Chip values, about ten characters and at most 14 (18 in an English edition); a longer chip is refused. Required on a changed cell (`b` alone in a 신설 scenario); ignored for `same`/`na`. |
| `small` | text or `null` | What the panel looks at. |
| `gist` | text | The panel head's one-phrase change. Required on a changed cell; 「같음」 (「해당 없음」) is filled in for `same` (`na`). |
| `blocks` | list | The panel body, below. For `same` and `na`, `[{"type": "same", "text": …}]`, optionally followed by one `missing` block (an unchanged screen whose state cannot be shown, [screens.md](screens.md)). |
| `src` | text or `null` | The panel's last line, after 「근거:」. |

## Blocks

Panel bodies and layer sections are lists of blocks. Each block has a `type`:

| `type` | Fields | Renders |
|---|---|---|
| `same` | `text` | 「같음.」 + text (`na` cells: 「해당 없음.」) |
| `include` | `file` | A script's output saved next to doc.json (`s1-p2.diff.html`, `erd.html`, `topology.html`). |
| `split` | `a`, `b`, `rich` | Side by side; `a: null` for a 신설 cell. `a` and `b` are text or a list of texts (a list). |
| `fields` | `rows: [{field, type, change, res}]` | The response field table. `change`: `add`, `del`, `mod`, `eq`. A `field` with no marks is shown as code; one with marks (``"`id`, `title` 외 3개"``) as written; a renamed field is `{"old": "start_time", "new": "starts_at"}`, shown as 「`old` → `new`」. `type` is shown as code, or `null`. |
| `logs` | `rows: [{branch, event, change, a: {emit, text}, b: {emit, text}}]` | The log rows and their legend. |
| `cost` | `label, a: {value, ratio}, b: {value, ratio}` | Bars; `ratio` is 0–100. |
| `table` | `head, rows, cmp, fold, head_last` | `head`: a header key (below) or a list of texts. `rows`: lists of texts, one per header cell. `cmp`: the AS-IS/TO-BE table style. `fold`: the summary text, or `null` to leave it open; the script adds 「(n행)」. `head_last`: only with `head: "user_action"`, below. |
| `details` | `summary, blocks` | A folded group (「payload 전문」, 「모델 코드 전후」). |
| `p`, `note`, `src` | `text` | A paragraph, a `.note`, a `.src` line. |
| `missing` | `text` | 「실물 없음: 」 + text, for a screen panel with no capture on either side. |
| `list` | `items: [text]` | |
| `h3` | `text`, `id` | |
| `stage` | as in `stages` | A screen stage outside a scenario. |

Header keys give the fixed headers in the edition's language: `api_fields` (필드, AS-IS, TO-BE, 시맨틱 변경), `data_fields` (테이블과 필드, AS-IS, TO-BE, 근거), `inputs` (입력과 상태, AS-IS, TO-BE, 근거), `links` (번호, 무엇이 오가나, 인증, 근거), `user_ac` (이슈 AC와 사용자 행동, AS-IS, TO-BE, 맡은 PR), `user_action` (사용자 행동, AS-IS, TO-BE, then the shipping unit given as `head_last`), `runs` (회차, 커밋, 확인한 것, 결과), `call_sites` (호출하는 곳, 파일, 읽는 필드 / Caller, File, Fields read: the API section's list of call sites). `call_sites` does not start with 「호출처」 / "Consumer" on purpose: structure_lint.py takes any table with that header for the compatibility table and checks its second column for 예/아니오.

`head_last` is a field of the table block, next to `head`: `{"type": "table", "head": "user_action", "head_last": "작업 트리 커밋", "rows": [["목록을 지운다", "없음", "「지우기」를 한 번 더 눌러야 지워진다", "포함"]], "cmp": true, "fold": null}`.

A renamed field in a `cmp` table is one object `{"old": "start_time", "new": "starts_at"}` that takes the place of the AS-IS and TO-BE cells; the first cell (what the row is about) stays. It spans both columns as 「`old` → `new`」 and counts as two cells when the row is matched against the header: `["시작 시각", {"old": "start_time", "new": "starts_at"}, "의미는 같다"]` under a four-column header.

## Stages

| Field | Type | Notes |
|---|---|---|
| `title` | text | Which screen. |
| `wide` | boolean, optional | Web capture (no device frame). |
| `a`, `b` | `{src, w, h, alt, marks}` or `null` | `src` is the image path (PNG, or WebP as the captures in examples/example-todo) relative to doc.json; `alt` is what is visible, and the script puts 「AS-IS. 」 or 「TO-BE. 」 before it. `marks`: `[{x, y, w, h, n, out, left}]`, the box in percent; `out` is `null` (number inside the box), `"down"` (hung below it), or `"up"` (above it); `left: true` aligns the number to the box's left edge. `null` on one side makes a solo stage and needs `missing`. A two-sided stage needs at least one box across the two captures; a change on one side only (added or removed) is boxed on that side only. |
| `missing` | text or `null` | The reason one side has no artifact. |
| `offs` | text or `null` | Why the two captures look misaligned. |
| `capnote` | text | 「mock 응답」 or 「실제 서버(mock 아님)」. |
| `callouts` | `[{n, side, a, b}]` | One per number, 1..k in order. `side`: `both`, `a`, `b`; the box `n` must be on the capture(s) `side` names. With `side` `a` or `b`, the other text is `null` or left out. Every box has a callout. |
| `same` | boolean, optional | `true` for two identical captures shown as evidence of 「같음」: no `marks`, no `callouts`, and the notes show 「두 캡처가 같다.」 (The two captures are the same.) then `note`. The stage gets the class `same`, and structure_lint.py does not ask it for boxes. |
| `note` | text or `null` | |
| `labels` | `[a, b]` or `null`, optional | Two texts that replace 「AS-IS」 and 「TO-BE」 everywhere in this stage: both figure captions, both ends of the slider and its `aria-label`, both labels of each callout, the `alt` prefixes, and the side named in `missing`. For a stage whose two sides are the new version at two moments ([screens.md](screens.md): 「옛 화면이 고치기 전」, 「고친 뒤」); the dashed and solid styles stay. |

## `base`, `chain`, `sections`, `compat`

- `base`: `{rows: [[kind, repo, commit, note]], runs: [[n, commit, what, result]]}`. `n` is the run number, `1` or `"1"`. `kind` is `asis`, `tobe`, or `capture` (the fixed labels), or any other text shown as written (「캡처 AS-IS 쪽」, 「박스」). A commit (here, in `runs`, and in `order`) that is a bare sha is shown as code; anything else is text with marks (``"`8243b68` 화면, 커밋 전 서버"``, 「커밋 전」, 「둘 다」). A `tobe` row's commit also appears next to that repo's tag in the header (the repo cell must match the name in `repos`), so a reviewer sees which head the page describes. `runs` is empty with fewer than two runs. An optional `note` (text) is a `.note` under the tables.
- `chain`: `{lead, branches: [{label, nodes}]}`, one to three branches. With one branch its `label` is `null`; with two or more every branch has a `label` (shown as 「갈래 n: <label>」). A node: `{layer, claim, where, ev, mark, focal, cross}`; `layer` is the node's bold name (text), `mark` is `add`, `del`, `mod`, or `null`, `ev` is a list of `file:line`; an entry with no marks is shown as code, one with marks as written (``"AS-IS `static/index.html:76`"``). A node with a `mark` needs `ev` or 「추정:」 in its claim, except a `focal` node with no `ev` (the user outcome): it is drawn without a marker, as the template draws it. One or two nodes over the whole path are `focal`.
- `sections`: `[{layer, lead, blocks}]`, `layer` one of `data`, `api`, `behavior`, `screen`, `user`. The h2 comes from `layer` and carries it as its id, so `[API 스펙](#api)` links to it; the compatibility h2 is `#compat`. A `stage` block in a section gets the id `stage-<n>`.
- `compat`: `{lead, rows, partial}`. A row: `{consumer, breaks, until, counts_as, old, when, safe}`. `until` names what ends an `upd` row: `reload`, `restart`, `update`, `expire`, `deploy_end`; `null` otherwise. `partial` is the 「부분 배포 상태」 note, or `null`. With the badge `no` and more than four rows the table is folded (「호출처별 표 (n행)」); with any other badge it stays open, since the breaking rows are what the reader came for.
