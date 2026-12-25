---
name: asis-tobe
description: Builds one HTML page that puts before and after side by side for a single change (a PR, a branch, uncommitted work, or PRs across repositories), covering data, API, behavior, screens and users. Use it when a reviewer or planner needs to see what a change does and in what order it ships, or when a PR body needs a before/after comparison. Not for the plain question whether something breaks, for code review, or for a single diagram.
---

# AS-IS / TO-BE

Find the layers a change touches. Put AS-IS and TO-BE side by side for each. Link the layers with arrows that carry evidence: "this field is dropped, so this response changes, so this disappears from (or appears on) this screen." If code changes but what the user sees stays the same, saying so is the conclusion. Do not invent changes.

`<skill>` in the commands below is this skill's base directory, the folder that holds this `SKILL.md`. A user-level install puts it at `~/.claude/skills/asis-tobe`, a project-level one at `<project>/.claude/skills/asis-tobe`. Replace it with the real path before running a command.

Two scripts need a package. Install nothing into the project:

- `diff_boxes.py` needs numpy: run it as `uv run --with numpy python3 -I <skill>/scripts/diff_boxes.py ...`.
- `render_check.mjs` needs puppeteer-core. If `find ~/.npm/_npx -path '*/node_modules/puppeteer-core' -maxdepth 4` prints nothing, run `npm install --prefix <work folder> puppeteer-core` and use `<work folder>/node_modules` as `NODE_PATH`.

## Principles

1. **Side by side.** AS-IS left, TO-BE right. Never stacked vertically.
2. **Compare real artifacts.** Payloads per 「실물 고르는 순서」 ([references/layers.md](references/layers.md), "API spec"), screens from real screenshots, schemas from real migration and model diffs. Without the real thing: 「실물 없음: <이유>」 ("no real artifact: <reason>"). Hand-made examples: 「예시(손으로 만듦)」 ("example (hand-made)").
3. **Draw only changed layers.** A layer is changed when what it compares comes out different, not when a file assigned to it was edited. An unchanged layer gets 「변경 없음」 ("no change") plus one line of evidence. No empty tables.
4. **Every arrow has evidence.** A `file:line` or a commit per link of the impact path. Without evidence, mark it 「추정:」 ("estimate:").
5. **Say who still uses the old spec.** Whatever keeps running old code after this ships: app builds already in the store, browser tabs still open on the old page, other services, other call sites such as an admin tool or a bot. This decides merge and rollout order.
6. **Summary first.** The summary box at the top alone must support the decision. It holds a one-sentence conclusion in the user's words (no field names or status codes), what changes for the user, how it ships, and whether it can be rolled back. 3 items or fewer per group; the 「사용자에게 달라지는 것」 table may hold six rows. One line under it says how much of the page was checked (the scope line). Then three question cards answer what any reader asks next. They are named by the question, not by a role: 「정해야 할 것」 (what the change decided on someone's behalf), 「먼저 볼 곳」 (size, the files to open first, premises the code states), 「직접 확인하는 법」 (check items, then how to run it). Rules: [references/document.md](references/document.md) ("Question cards"). A decision turns on the badge and the rollback, so they are the most visible things on the first screen. Say each fact once. A sentence already in the conclusion or the warning is not repeated in the lead, the question cards, or a scenario. Everything below is evidence. Fold long payloads and exhaustive tables into `<details>`; do not delete them. No introduction, progress narrative, or closing remarks.
7. **Layout is content.** At 420px width the page must not scroll horizontally (only tables may). Body width capped at 880px; only tables and side-by-side comparisons use full width. `code` inside tables only for identifiers; only file paths and identifiers are monospace, Korean descriptions never. Sentences around 70 characters, modifiers cut. Two color schemes switched by a toggle above the title: default Dusk, beige (AS-IS) and slate blue (TO-BE); Bloom, pink (AS-IS) and mint (TO-BE). Do not follow the system dark-mode setting. Dashed and solid lines always accompany color. In-line code highlights use the light `--a-mark`, `--b-mark`, not the dark chip colors. Render once in each scheme and once at 420px.
8. **Industry terms, explained once.** Use words developers, QA, and planners understand immediately. In the Korean document use 레이어, 필드, API 스펙, 호출처, deprecated, breaking change, mock 응답, with a plain explanation in parentheses on first use only (e.g. codegen(서버 스펙으로 자동 생성한 타입 파일) — "type files auto-generated from the server spec"). For internal jargon (「AC」, made-up screen nicknames), state what it is on first use. Glossary: [references/terms.md](references/terms.md). If a term blocks you, read it there; do not skip the step.

## Layers

| Layer | What to compare | Where the real artifact comes from |
|---|---|---|
| Data (데이터) | Tables, fields, types, enums, constraints, indexes. An entity diagram of only the changed entities, and the model code | Migrations, ORM schema (prisma etc.), DDL diff |
| API spec (API 스펙) | Request and response payloads, events, codegen types. Per-field additions, removals, type changes, semantic changes | OpenAPI diff, response DTOs, test fixtures |
| Behavior (동작) | The result the server and client produce for the same input | Test assertion diff, state transition code |
| Screen (화면) | Two captures of the screen in the same state | The project's screenshot tool ([references/adapters.md](references/adapters.md), 「프로젝트 어댑터」) |
| User impact (사용자 영향) | What users can now do or no longer do, numbers that change. Includes intermediate states caused by rollout order | Issue AC, the sum of the layers above, compatibility table |

Per-layer rules, read in step 4 for each layer that changed: [references/layers.md](references/layers.md).

## Procedure

### Working files

Work in a folder outside the repos. At the start, copy [references/doc.skeleton.json](references/doc.skeleton.json) there as `doc.json`: it holds the document's facts, and steps 4 to 8 fill it section by section. You never write HTML: `scripts/build.py` renders the JSON into the page, with every class, id, fixed label, and count. **Read [references/document.md](references/document.md) before you write anything into it**: it says where each fact goes, and [references/doc-json.md](references/doc-json.md) gives each field's shape. Scripts print HTML; save each output next to `doc.json` and name the file in an `include` block (`erd.html`, `model-1.diff.html`, `payload-1.diff.html`, `s1-p2.diff.html`). Step 9 builds the document (`<doc.html>`) from `doc.json`. Every gate reads the built document, so the gates named in steps 7, 8, and 9 run after that build, and again after every fix. For two languages keep one file per language in the same folder (`doc.ko.json`, `doc.en.json`); `code_diff.py` and `erd.py` take `--lang`, so save their output once per language too (`erd.en.html`).

### 1. Set the scope

- PR input: get the diff **by PR number** (`gh pr diff <n> -R <repo>`). A path or branch alone gives a stacked PR main as its base and mixes in other people's changes.
- Issue input: find the PRs in each repo (`gh pr list -R <repo> --search <key> --state all`). Two or more repos go in one document.
- No PR: `git diff <base>...HEAD` in the worktree. `<base>` is the fork point, computed from the repo root. Local `main` is stale and mixes in hundreds of files:
  ```
  git fetch origin main
  git merge-base origin/main HEAD
  ```
  If the diff includes files unrelated to the issue, the base is wrong. Recompute before splitting into layers.
- No remote: skip the fetch and take the base the user names, else the commit the work started from (`git merge-base main HEAD`, or `HEAD` itself for uncommitted work).
- Uncommitted working tree: AS-IS is `HEAD`, TO-BE is the working tree. `git diff HEAD` misses new files, so also read `git ls-files --others --exclude-standard`. Wherever a head sha is asked for, write 「커밋 전」 ("not committed"). Do not commit, stash, or check out to make the comparison.
- No PR or issue: the target is named by what it is (「<repo> 작업 트리 변경」, 「<branch> 브랜치」). The rollout order names each unit that ships (a branch, 「작업 트리 커밋」, 「커밋 <sha>」): a row of the rollout order table whose PR cell names it, or the one-line 「배포」 when there is one step ([references/document.md](references/document.md)). The issue key is dropped, not invented.
- Per repo, write one line `<repo> <short base sha> → <short branch sha>`. Use it verbatim in the report. In the document, PRs and shas go once in the summary's rollout order (the table, or the one-line 「배포」) and the base table ([references/document.md](references/document.md)). The build copies each repo's TO-BE commit from the base table to its repo tag in the header, so a reviewer can compare it with the PR's current head; you do not write it there.

### 2. Assign changed files to layers

Each file goes to one or more layers; if unclear, open it. Test files are not assigned; they are evidence for the Behavior (동작) layer. This table decides which layers you examine. A layer gets a section only if what it compares changed (principle 3): step 3 can find Screen unchanged though its files were edited. The table is working material and is not printed in the document.

### 3. First decide whether the screen actually changes

Even if screen code changed, ask before capturing: **is the changed branch reachable with current data?** Pick one value the branch depends on and find whether the server actually produces it.

```
# Example: removed the branch where the app showed a 「품절」 (“sold out”) badge when stockState === 'SOLD_OUT'
git -C <server repo> grep -n "SOLD_OUT" -- <source files>      # does the server put this value in a response anywhere?
git -C <app repo> grep -n "stockState" -- <generated types>   # values the generated type allows
```

No server code setting the value (only type or enum definitions) means unreachable, even if the generated type allows it. Record the `file:line` as the evidence for 「변경 없음」.

If only the place that computes a value moves (e.g. the server's `ERROR` is now computed by the app as `lastError`), put both formulas side by side with their `file:line`. Same value for the same input: same screen. Different: find one input that yields a different value and capture that state.

- Reachable: capture in step 4.
- Unreachable: the Screen layer is unchanged, though its code changed. It gets no section and its pill is off. Its line under 「변경 없는 레이어」 is 「화면: 현재 데이터로는 변경 없음. <이유와 근거>」 ("Screen: no change with current data. <reason and evidence>"). The scenario's screen cell stays 「같음」. After its line of evidence, the panel names the state no data reaches in one 「실물 없음」 line and shows its old appearance via the test strings whose assertions checked that state, or the rendering code's `file:line` when no test did. If confirmation is needed, capture one representative scenario and show sameness with md5. When another changed branch is reachable, the layer is changed, and this judgment is a line in its section.
- Unsure: capture.

### 4. Collect real artifacts per layer

**For each changed layer, read its section in [references/layers.md](references/layers.md) first.** It says what to collect, from which source, and with which script.

- **Data**: an entity diagram of the changed entities (`scripts/erd.py`), the model code before and after (`scripts/code_diff.py`), and a field table.
- **API spec**: the payload before and after (`scripts/code_diff.py`), a per-field table with the semantic change, and the call sites. Call sites include the released version: `git grep -n <field> <sha>` on the code already in users' hands ([references/adapters.md](references/adapters.md), "Finding the released version"). Its result decides the badge and the rollout order.
- **Behavior**: `입력·상태 | AS-IS | TO-BE | 근거(테스트 이름)` (input/state | AS-IS | TO-BE | evidence (test name)). When the change adds, removes, or rewires a part that runs on its own (a service, a function, a scheduled job, a queue, a database server, an outside account), also the topology of the parts involved, before and after (`scripts/topology.py`).
- **Screen**: **read [references/screens.md](references/screens.md) ("Capture") before capturing.** Skip capturing only when the platform cannot be captured (e.g. native) or step 3 found the branch unreachable; then write 「실물 없음: <이유>」 plus test assertion strings. If unsure, capture. Decide the badge (step 6) before you take the two builds apart: a badge that is not 「호환」 needs its broken state captured too. Keep the builds and the seeded copies of the data until step 10 has re-measured what it needs; the servers themselves can be stopped and started again.

Scripts print HTML. Save each output to a file next to your `doc.json` and name it in an `include` block; the build pulls the files in (step 9). Never paste script output into the JSON, and never write a diff or a diagram by hand: you give `erd.py` and `topology.py` names and relations, never coordinates. A figure neither script draws (a flow of steps, a sequence, a state machine) is a table.

### 4b. Fill the scenario rail

**Read [references/scenario-rail.md](references/scenario-rail.md) before filling 「시나리오별 전후」.** A scenario is one thing one actor goes through once, or one event; about three per document. Each has six cells in a fixed order (준비, 요청, 응답, 화면, 로그, 결과) and a head block. Never reorder or drop a cell: a cell that did not change says 「같음」 with its evidence, and one that does not apply says 「해당 없음. <이유>」. `structure_lint.py` (step 9) checks the shape: the six cells and their ids, the changed-cell count, the chips. Cell names for other domains are in [references/domains.md](references/domains.md); only web and app development has been validated with a real document.

### 5. Link the impact path

One line at a time, in layer-table order. Each line starts with what the previous line ended on: the field, call, or screen the reader just met. It ends with the new fact, because the reader takes the end of a line as its point (Gopen and Swan, "The Science of Scientific Writing", topic and stress positions). The same holds for scenario cells and `.lead` lines: put the consequence at the end of the sentence, not in a trailing clause after it. A hypothetical example of the format:

```
[데이터] orders.status enum 에 PARTIALLY_REFUNDED 추가 (migrations/20261101_x.sql)
  → [API 스펙] GET /orders/{id} 의 status 가 새 값을 낼 수 있다 (openapi.yaml +1줄)
  → [화면] 주문 상세 배지에 「부분 환불」 (order-badge.tsx:40)
  → [사용자] 부분 환불 주문이 「환불 완료」로 잘못 보이지 않는다
```

Branches get separate lines. If the screen does not change, the path ends at API spec or Behavior, and user impact comes from the compatibility table.

In HTML, use the template's `.chain` nodes: a layer tag (`<b>`), a one-sentence claim (`.claim`, preceded by a change marker, followed by repo and module `.where`), and evidence rows (`.ev`).
- **Subtract first.** Consecutive nodes in the same repo and layer merge into one node with multiple evidence rows. 7 nodes or fewer; if more, split by repo.
- **1–2 focal points.** `.focal` (filled tag) only on the breaking link or the result the user sees.
- **Boundaries by line style.** `.cross` (dashed) when the next node crosses a repo or network boundary.
- **Changes by symbol.** `.kd add` (+ added), `.kd del` (− removed), `.kd mod` (~ changed); never color alone. Pass-through nodes get no marker.

### 6. Compatibility and merge/rollout order

**Read [references/compatibility.md](references/compatibility.md) before filling the compatibility table.** When the Data or API spec layer changed, first name the change phase: expand, migrate, contract, or a swap that does expand and contract in one release ("Change phase"). Each has a usual verdict, so a badge that disagrees with it sends you back to the rows. A changed path that runs only under a flag is judged with the flag on, and turning it on is a rollout step of its own ("Behind a flag"). One row per call site already found: `호출처 | 깨질 수 있나(예/순서를 어기면/새로고침 전까지/아니오) | 구 스펙 사용(근거) | breaking 조건 | 안전해지는 시점` (call site | can it break (yes / if order is violated / until refreshed / no) | uses old spec (evidence) | breaking condition | when it becomes safe). Exhaustive risk hunting is a separate review, not this document.

One summary badge, the worst row:

1. `.brk yes` (breaking change). An old call site stays broken whatever order you ship in.
2. `.brk ord` (「배포 순서를 어기면 깨짐」, "breaks if rollout order is violated"). An order of merges and deploys avoids it.
3. `.brk upd` (「새로고침 전까지 깨짐」, "broken until refreshed"). An old consumer already running is broken only until it is refreshed.
4. `.brk no` (「호환」, "compatible"). Breaks in no order. Never with a consumer outside the repo you could not look at when this change removes, narrows, or redefines something it might use: that is `yes`, judged by the contract, with a 「리포 밖 호출처」 warning ("Consumers you could not look at" in the reference).

Five questions are asked of every change, whatever the consumer. The reference has the rule for each, and for each kind of consumer (a page the server serves, an installed app, nothing released yet).

- What does the old consumer read? A released version that reads a removed or changed field breaks when the server ships first.
- What does it send? A request the new server now rejects breaks it. So does a request the server accepts while clearing a field the old consumer has never heard of: 200, and the data is gone.
- What does old server code do while it still runs beside the new one? During a rolling deploy it reads and writes the migrated data. How the service is deployed: [references/adapters.md](references/adapters.md), "Deploy method". When the only safe order stops every old instance first, shipping needs downtime, and the summary says so.
- What did old code leave behind? Jobs already queued, cache entries, sessions, client-stored state in the old shape are read by new code.
- What does a new client meet on an old server? A page served by a new instance can call an old one during a rolling deploy, and a client that adopted the new contract breaks if the server is rolled back.

`yes`, `ord`, or `upd`: write that one breakage in a `.warn` block directly under the summary conclusion (rules in [references/document.md](references/document.md)). Data that shipping itself loses or hides gets a second `.warn`, labelled 「기존 데이터」, whatever the badge.

Whatever the badge, state whether shipping can be undone: after this ships and its migration has run, can the previous version run again on the same data? 「가능」 means the previous version starts on the data as it is after shipping, shows the records users wrote since, and leaves what it does not know where it is. A value it has never heard of (a new field, a new kind of record kept in a table of its own) is not shown while it runs. That is the feature being gone, which every rollback means, and it is still 「가능」; the body says what is not shown, that it stays stored and returns when this version is put back, and what records written meanwhile will lack. 「불가」 is one of three cases, and the body says which:

- The previous version does not start, or its requests fail, on that data: a column it reads is gone or renamed, values were converted, or a stored value is one it cannot parse (an enum member it does not know).
- It starts, but records it used to show now live in a store it never opens, so everything written since is out of sight. The body says the data stays intact and returns when this version is put back.
- It runs and destroys what it does not know: its save, in the page or in the server, writes the whole record back and the new field is gone, or a job of its own deletes rows it cannot read. Read the previous version's write path for this. The body says what is lost.

When you ran both versions, also open a copy of the migrated data with the AS-IS binary: see whether it starts and reads, then save one record with it and read the stored data back to see what the save left. What it did decides the label. When you could only read, the migration and the previous version's read and write paths decide: a rebuilt table, a dropped or renamed column, converted values, and no down migration mean no. Write the result in the summary's rollback block, labelled 「되돌리기 가능」, 「되돌리기 불가」, or 「되돌리기 확인하지 못함」. Use plain words: what going back means and what the way back is (a backup taken before the deploy). The error text goes after it.

Then number the merge and rollout order: per PR 「즉시 머지 가능」 ("ready to merge") or 「<조건> 뒤」 ("after <condition>"), plus one line on the partial rollout state, in the `.note` under the compatibility table: what happens when only one side has shipped, including the reverse order.

### 7. Mark the changed spots on screens

**Read [references/screens.md](references/screens.md) ("Stage layout", "Boxes") before this step.** Every screenshot pair gets boxes on the changed spots; never leave just the picture. Coordinates: `python3 -I <skill>/scripts/diff_boxes.py <ASIS.png> <TOBE.png>` (same scenario, same viewport width). One side only or no capture: that side `null` with `missing`, or a `missing` block in the panel; no script.

Gate, run on the built document (step 9) for every document, with or without screen pairs:

```
NODE_PATH=<node_modules containing puppeteer-core> node <skill>/scripts/render_check.mjs <doc.html> <out-dir>
```

`NODE_PATH` is a `node_modules` that contains `puppeteer-core`; the script drives the system Chrome. The project's adapter note names it ([references/adapters.md](references/adapters.md)). The output also reports `foldedHeight`, the page height at 1280px before anything is opened. The limit is about 3,000px times the number of scenarios plus one; the summary and the layer sections count as the one more. Past it, fold more or drop a stage that repeats another. If everything still open is something a rule keeps open, leave it and say so in the report. Finish only when `outside` (boxes or their numbers outside the image in that `.shot`), `overflowX` (horizontal scroll at that width), and `consoleErrors` (script error or broken image path) are all empty arrays. Then open `render.pair<N>.png`. If a box border touches text, widen it. If a number covers text, hang it outside with `out` ([references/screens.md](references/screens.md)).

### 8. Produce per language

- Output language follows the request; unspecified means a single Korean document. Two or more languages: one file each (`asis-tobe.ko.html`, `asis-tobe.en.html`).
- Capture screenshots in that edition's locale; no en screens in the ko edition. On-screen text quoted in callouts is that language's actual screen text.
- Follow that language's editing procedure in [references/terms.md](references/terms.md). The English edition is rewritten as English technical writing, not translated.
- Gate per edition, on the built document (step 9): `python3 -I <skill>/scripts/text_lint.py <doc.html>`. Fix what it reports: modifiers, long sentences, long parentheticals, overused emphasis, mixed terms for one concept (`term-mix`), translationese (`transl`, ko only), and Hangul left in the English edition. Criteria: 「줄바꿈과 꾸밈말」 ("Line breaks and modifiers") in [references/terms.md](references/terms.md). `cell` and `dense` findings map to rules in [references/document.md](references/document.md).
- Cross-check editions: number of summary items, order steps, table rows, box numbers.

### 9. Produce the document

- **Finish the facts.** By now `doc.json` holds the scenarios, the layer sections, and the screen stages. Fill what is left by [references/document.md](references/document.md): the header, the summary, the question cards, the base table. Replace every `{{…}}` hint. Fixed labels are not yours to write: `lang` picks them.
- **Build.** `python3 -I <skill>/scripts/build.py doc.json --out <doc.html>`. It checks the JSON against [references/doc-json.md](references/doc-json.md) and names every field that does not fit, then renders the page, computes what is derived (the badge from the compatibility rows, the layer pills, the scenario tallies, the scope line's marked counts), pulls in the include files (step 4), and puts every screenshot inside the HTML. The result is one file that still opens after being sent anywhere. Build before the gates of steps 7 and 8: they read the built document. To fix something, edit `doc.json` and build again; never edit the built file.
- Save location: the project's documentation rules or its adapter note if any (e.g. `docs/<repo>/<YYYYMMDD>_<slug>/asis-tobe.html` plus an index update). Otherwise `~/Downloads/asis-tobe-<slug>.html`. Report the absolute path. Keep `doc.json`, the included files, and the PNGs in your work folder (the markdown edition needs the PNGs); do not leave them next to the document.
- Gate: `python3 -I <skill>/scripts/structure_lint.py <doc.html>`. It reads the structure, not the facts: placeholders left in, a scenario without its six cells, a changed-cell count that does not match the rail, a badge that is not the worst row of the compatibility table, a box number without its callout, scope-line counts that differ from the page. Finish only when every count is 0. Until step 10 the scope line says 「다시 돌리지 않음」, which is true at that point; step 10 replaces it with the numbers.
- On request, a markdown edition for the PR body (see document.md).

### 10. Verify the facts before reporting

A document that passes `structure_lint`, `text_lint`, and `render_check` can still state a wrong sha, count, or boundary: those gates do not read facts. Check your own draft the way Chain-of-Verification does (Dhuliawala et al., arXiv 2309.11495). List the checkable claims. Answer each one again from the source without looking at the draft. Then fix the draft where the two differ.

1. **List the claims.** Go through the summary cards, the warning block, the rollout table, and the compatibility table. Collect every claim of these kinds: a sha or PR number, a count (「+13줄」, 「6개 빌드 중 3개」), a time, a boundary (「<sha> 이후 빌드부터」, 「1.0.1 부터」), a 「0건」 / 「같음」 / 「읽지 않는다」, a `file:line` reference, a quoted test name or on-screen text. Usually 10 to 20 claims.
2. **Re-run, do not recall.** Start with the references: `python3 -I <skill>/scripts/evidence_check.py <doc.html> --repo <path>@<TO-BE>..<AS-IS>`, one `--repo` per repo, `WORKTREE` as TO-BE for uncommitted work. It reports every `file:line` and sha on the page that does not exist. It cannot tell whether a line supports its claim; the re-runs do that. For each claim run the command that produces it again (`gh pr view`, `gh pr diff --stat`, `git show <sha>:<path>`, `git grep -n <field> <sha>`; with no PR, `git diff --stat <base>`, `git ls-files --others`) and read the output. A claim you measured by running the software (a response, a row count, a restart) is measured again. First confirm that what you measure is what you name: the process listening on the port (its PID: `lsof -nP -iTCP:<port> -sTCP:LISTEN`), that binary's checksum, and the data store it has open (`lsof -p <PID>`). A server that opens its store for each request shows nothing there; read where it points from its environment or arguments instead (`ps eww -p <PID>`), and for an interpreted app take the checksum of its source files. A server you thought you stopped answers with old data and looks like a finding. Requests that write change what you measure. Re-measure against a fresh copy of the data taken before the first measurement, not the store the first run already wrote to. Notes and memory from earlier steps are not evidence here: the wrong value is usually already in them. If you can start a subagent, hand it only the claim list and the repo paths, not the draft and not your notes, and let it answer each claim by running the command; then compare its answers with the draft yourself. An answer cannot copy a wrong value it never saw (the paper's factored variant). A 「0건」 needs a search that ran. Check the command's exit status and quote its pattern: a search that failed (a shell glob error, a wrong path) prints nothing too.
3. **Boundaries need both sides.** 「<sha> 부터 그린다」 is confirmed only by two outputs: the first sha that does it and the build just before it that does not. With N released builds, record the result per build (a row each), not a summary sentence written from memory. An unverified boundary is 「추정:」.
4. **Follow each newly written value to its other readers.** For every value this change starts writing or stops writing, find the flows that copy, restore, revert, duplicate, export, or delete the owning record, and the update requests an old consumer still sends for it (step 6). Start from the entry points (routes, commands, jobs): the words alone match unrelated code (a `restore` constructor, a `Duplicate` error). State in one line whether each flow carries the value (e.g. 「버전 되돌리기는 이 필드를 되돌리지 않는다. <file:line>」). A project with no such flow at all gets one line saying so with the 0-hit grep. These lines go in a short list (`<ul>`) at the end of the Data section, one flow per item. Not found in the time available: 「확인하지 못함」, not silence.
5. **Stacked PRs.** If a PR's base is another PR's branch, the rollout table says which PR must merge first and into what, even when it is already merged.
6. **Fix and re-gate.** Correct `doc.json`, set `scope.rerun` and `scope.fixed` ([references/document.md](references/document.md), "Scope line"), build again, then rerun step 9's `structure_lint`, step 8's `text_lint`, and step 7's `render_check`. Fast path: a change with no released consumer, no counts, and one repo usually has under five claims. Check them and move on.

## Report (보고)

```
AS-IS/TO-BE: <대상>
  <repo> <기준> → <브랜치>
  <repo> <기준> → <브랜치>
바뀐 레이어: … / 변경 없음: <레이어>(<근거>)
문서: <절대 경로>
실물 없는 항목: <있으면 무엇과 이유>
찾은 명령: <어댑터 노트에 없어 직접 찾은 것. 없으면 없음>
배포 순서: 1. … 2. …
검증: 다시 돌린 주장 <n>건, 고친 것 <n>건(<무엇>)
```

Field names are literal and stay in Korean: `AS-IS/TO-BE:` (target), `바뀐 레이어:` (changed layers), `변경 없음:` (unchanged), `문서:` (document), `실물 없는 항목:` (items without a real artifact), `찾은 명령:` (commands you had to find because no adapter note gave them, so the user can save them in one; [references/adapters.md](references/adapters.md)), `배포 순서:` (rollout order), `검증:` (step 10: how many claims you re-ran and what you corrected; if you did not re-run, write 「검증: 다시 돌리지 않음」 and why). Placeholders: <대상> target, <기준> base, <브랜치> branch, <레이어> layer, <근거> evidence, <절대 경로> absolute path, <있으면 무엇과 이유> what and why, if any. Values follow the conversation language.

## What not to do

- Do not fabricate a plausible payload or screen without a real artifact and present it as TO-BE.
- Do not hunt risk beyond the compatibility table. The 「먼저 볼 곳」 card points at where the change is heavy and quotes premises the code states; it does not audit them. Note an unintended change you notice in the 「의도 밖 변경」 ("unintended changes") section and stop there.
- Do not modify code.
- No confidential data (e.g. customer records, real users' personal information) in examples. Use fixture values.

## Project adapters

[references/adapters.md](references/adapters.md) says where a project's screenshot commands, generated-code paths, released-version lookups, deploy method, `NODE_PATH`, and PR image branches come from: the project's adapter note, else what is found in the repo. It also has recipes for EAS apps and hand-deployed web.
