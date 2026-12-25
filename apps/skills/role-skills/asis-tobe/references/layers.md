# Per-layer rules (step 4)

Read the section of each layer the change touches before collecting its real artifacts. A layer the change does not touch needs no reading here: it gets 「변경 없음」 ("no change") and one line of evidence. So does a touched layer whose comparison comes out the same (SKILL.md, principle 3).

Two rules hold for every layer.

- Judge from the source and schema diff, not from build output. A stale `dist` or generated client says "no change" when there is one.
- Scripts print HTML. Save each output to a file next to your `doc.json` and name it in an `include` block ([document.md](document.md), "Building the document"). Never paste script output into the body, and never write a diff or a diagram by hand.

## Data

Three parts, in this order.

1. **Entity diagram**, open. Only the changed entities and the ones directly attached, 6 or fewer per side. Past that, keep the changed ones and their nearest neighbours, and say in the `.src` line which were left out. Write them as JSON and let the script draw both sides as inline SVG: `python3 -I <skill>/scripts/erd.py <spec.json> > erd.html` (the spec format is in the script's header). Never draw the SVG by hand and never load a diagram library: the page is self-contained. The script compares the two sides and marks added, removed, and changed fields and entities itself. So write each side as it really is at that commit: names, types, keys, and nullability from the migration or schema, not from memory. A rename shows as a removal and an addition; say it is a rename in the field table.
2. **Model code**, folded (`<details>`): the model as the code holds it (struct, class, ORM schema) at the base and now. One line diff per model: `python3 -I <skill>/scripts/code_diff.py <ASIS.txt> <TOBE.txt> --label "<name (path)>" --start-a <line> --start-b <line> > model-1.diff.html`. A new or removed model uses `/dev/null` for the missing side. The script computes the changed lines and prints both views (나란히 side by side, 합쳐서 unified) for the reader to switch. Never mark lines by hand.
3. **Field table**, folded: what the diagram leaves out (defaults, constraints, indexes, handling of existing rows). Check separately: field addition, removal, rename, type change, nullable change, default value, enum values, unique, FK, index.

- A single changed field with no relation involved needs no diagram: one row in the field table, shown open.
- If AS-IS had no stored schema (in memory, a file), give only `tobe` to the script, with `asis_note` saying where the data lived (`file:line`) and what is lost on restart. The model code is then the AS-IS evidence, so leave that `<details>` open. The migration that creates the first tables is TO-BE, even when it only writes down the in-memory model.
- When both of the two rules above hold (one field added to data kept in a file with no schema), the single-field rule wins: no diagram, the field table open, the model code folded.
- If the migration is not in this PR and has already shipped, write 「이미 반영(<커밋·PR>)」 ("already applied (<commit/PR>)") and take AS-IS as the state after it. If this PR is its cleanup, that fact is the first link of the impact path.
- If there is a data backfill or handling of existing rows, add a 「기존 행」 ("existing rows") row to the Behavior layer.

## API spec

**Which payload is the real artifact (실물 고르는 순서).** Server test fixture > OpenAPI example > recorded real call > client mock response. Take the first that exists in full. A higher source may be only partial: a fixture built from variables, or tests that build the request inline and assert field by field. If you also recorded a real call, show the higher source in the scenario's request or response panel and the recorded call as the full payload in the API spec section. Label each with its source. A recorded call carries values that differ on every run (ids, timestamps). Compare such payloads with `code_diff.py --mask id,time`, so a new id is not counted as a changed field, and say so in the source line. A client mock (e.g. a fake response for screenshots) is not the server's real artifact. Write the chosen source's path under the payload. If the fixture is built from variables with no full JSON, transcribe it from the test's expected values. Label it 「예시(테스트 기대값에서 옮김)」 ("example (transcribed from test expectations)") and use `…` where shortened. Do not fill in fields absent from the expected values; leave them `…`. If you borrowed a value from elsewhere (a mock response, etc.), note the source next to that field.

**What to collect.** The payload before and after as a line diff from `scripts/code_diff.py`, the same script as the model code: one call per payload, each saved to its own file (`> payload-1.diff.html`), `--context 3` for long ones, `--mask id,time` for recorded calls. Below it, `필드 | AS-IS | TO-BE | 시맨틱 변경` (field | AS-IS | TO-BE | semantic change). A name- or type-only change merges both cells into one: give `{"old": "start_time", "new": "starts_at"}` in place of the AS-IS and TO-BE cells.

- The 「시맨틱 변경」 ("semantic change") column of the field table is the core. Even if name and type are the same, if what the value means changes (e.g. a value the server computed and sent becomes a directly stored value), record it here.
- If an enum narrows, point out in the call site table the side that sent old values; if it widens, the side that receives unknown values.
- If request validation (.strict, required fields) changes, add a 「옛 요청을 보내면」 ("if an old request is sent") row to the Behavior layer.
- Events, webhooks, and queue messages are API specs too. Do not look only at HTTP.

**Call sites.**

- `git grep <field>` in each repo, **from the repo root** (a subdirectory makes paths relative and returns 0 hits).
- **Also on the released version**: `git grep -n <field> <sha>`. A working-tree grep cannot see the released version, and its result decides merge and rollout order and the badge. **Read [adapters.md](adapters.md) ("Finding the released version") before doing this.**
- Codegen output is not a call site; it is regenerated from the server spec. Note separately 「다시 뽑으면 무엇이 바뀌나」 ("what changes if regenerated").
- Also `git grep` the removed field in the client's mock responses and test fixtures. If it remains, typecheck may break once codegen is regenerated after the server ships. List those files as the last rollout step (「codegen 재생성과 fixture 정리」, "regenerate codegen and clean up fixtures").

## Behavior

`입력·상태 | AS-IS | TO-BE | 근거(테스트 이름)` (input/state | AS-IS | TO-BE | evidence (test name)).

- Lines in the test diff where assertions changed are the behavior changes. Use test names as row names.
- Record only 「같은 입력, 다른 결과」 ("same input, different result"). If a refactor yields the same result, 「변경 없음」 ("no change").

**Topology (구성 전후).** Only when the change adds, removes, or rewires a part that runs on its own: a service, a function, a scheduled job, a queue, a database server, an outside account. A change inside one part needs none, and a new table or file inside an existing part is the Data layer's, not a new part. It opens the Behavior section, under an h3 「구성 전후」. Write the parts and the calls as JSON and let the script place and draw both sides: `python3 -I <skill>/scripts/topology.py <spec.json> > topology.html` (the spec format is in the script's header; add `--lang en` for an English edition).

- You name zones (where a part runs), parts, and links. You give no coordinates and never edit the SVG: the script chooses rows and columns, keeps lines horizontal and vertical, and keeps them out of boxes and of zones they do not touch. A hand-placed diagram has diagonal lines through its boxes; `structure_lint.py` reports any figure a script did not draw (`hand-svg`).
- Write each side as it really is. A part that already runs goes on both sides with the same id, so the script marks only the parts that are new (+), gone (−), or renamed (~), and draws a link as new or gone when the other side has no link between the same two parts. A second call between two parts that already talked is not marked; its number and label say it. Leave AS-IS out only when none of the parts ran before, and say in `asis_note` what did the work; a side left out marks every part new.
- A part is something that runs on its own. A part inside another (an agent in a workflow, a tool run inside a build) is a sub line of that part. Work a person did by hand is not a part: when the change replaces it, draw the tool the person used, in a zone named for where it ran (「개발자 노트북」), and say in its sub line that a person drives it.
- Take the parts and links from what deploys and connects them: infrastructure code, the deploy config, the line where a client is built with its URL or token. Not from memory.
- A link with a number is one call, in order. Two calls between the same two parts at different moments are two links with two numbers; `both` is for one exchange that goes both ways. A link that is not a step (a secret read at start, a model call) has no number.
- Give every numbered link a `label` (all of them or none; some is an error): the script then lists the steps under the diagram, and a label on a link without a number is listed after them. A link you have no evidence for gets `"est": true`, which puts 「추정:」 before its label, so it counts in the scope line. The evidence of the others goes in one folded table under the diagram whose rows are the numbers (`번호 | 무엇이 오가나 | 인증 | 근거` — number | what goes over it | authentication | evidence), each row with a `file:line`.
- Keep the parts that changed and their direct neighbours: 12 parts and 5 zones a side at most, 5 parts in a zone on one side and 6 over both. If the script reports crossings, or a number it could not place, drop links that are not steps or split the diagram in two; do not redraw it. A second diagram is a second file with its own id prefix (`topology.py <spec-2.json> --id topo2 > topology-2.html`) and its own include line.
- A flow of steps, a sequence, or a state machine is not drawn: it is a table (`단계 | AS-IS | TO-BE`, with who does each step when that is what changes).

## Screen

How to capture is in [screens.md](screens.md) ("Capture"); read it before capturing. Whether the screen changes at all is SKILL.md step 3.

- Capture with the same screen scenario, same data, same language, same size. If they differ, it is not a comparison.
- If a removed branch only ran on a value the server already no longer sends, the current screen is the same. Then one representative scenario showing sameness (md5) is enough to capture.
- If several states changed (normal, error, empty), one row per state.
- Note that web-captured screens do not reflect font scaling.
- Point out the changed spot in the screenshot in one line of text (「카드 제목 끝의 「품절」 배지가 사라졌다」, "the sold-out badge at the end of the card title is gone"). Never leave just the picture.
- Skip capturing only when the platform cannot be captured (e.g. native) or step 3 found the branch unreachable. Then write 「실물 없음: <이유>」 plus test assertion strings. If unsure, capture.

## User impact

- Do not copy the issue AC verbatim. Rewrite in terms of what the user sees, taps, and learns.
- If numbers change, such as operational metrics or billing, state in which direction and by how much (if known).
