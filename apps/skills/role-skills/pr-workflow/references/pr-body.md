# PR body

The body is the material a reviewer needs for the two judgments in `SKILL.md`: does the change produce the intended result, and does it bring new risk to security, data or availability. Leave out what serves neither: the list of changed files, how the refactoring was done, notes per commit. The diff and the commit messages already show those, and the reviewer pays to read them without being able to judge with them. When the material you were given lists such changes, say in one line outside the body what was left out and why, so the user can put it back if their team expects it.

## Before writing

- **Start from the problem, not from the changes.** Answer in one sentence: what problem of a user or a system does this PR solve? If no sentence comes, the PR is scoped wrong or is too large. Say that instead of writing around it.
- **CI first.** Read the CI configuration, find the build, test, lint and format commands it runs, and make them pass locally. A PR with failing CI makes the reviewer ask whether it is still in progress, and every fail-and-push adds a notification that buries the real ones.
- **Automatic fixes.** Before running a formatter or a lint fix, note the files `git status --short` lists. If the fix touched files unrelated to this PR, stage only the related files, revert only the files that were clean before, and add one line to 「알려진 위험」. A file that already had uncommitted changes is not reverted: ask the user.
- **Title.** A linked ticket goes first in the title: `[SHOP-412] 품절 도서의 장바구니 담기 막기`. The tracker links PR and ticket by that number. Take the form of the prefix and the language of the body from the repository's recently merged PRs (`gh pr list --state merged --limit 20 --json title`). With several tickets, only the main one goes in the title and the rest are linked in 「관련 문서」. Code identifiers, paths, commands and log text are not translated.
- **Ticket number.** Use the one found in the conversation, the branch name or the commit messages. If there is none, ask once, just before posting. Do not make one up. If the answer is "none", or no answer comes, post without a number and write 「연결할 티켓 없음」 with the reason in 「관련 문서」; only the title changes if a number turns up later. Once told "none" in a conversation, do not ask again for the next PR.

## The six sections

Write them in this order and drop none. A section with nothing to say holds 「해당 없음」 (not applicable) and the reason in one line: an empty or missing section makes the reviewer wonder what was forgotten. The titles are literal. When the repository's PRs are written in another language, translate the titles and keep the order.

| Section | What it serves | What goes in |
|---|---|---|
| `## 해결하려는 문제` (the problem) | premise of judgment 1: fixes the result to reach | who was affected and how; the scope this PR takes, in one sentence |
| `## 보장하려는 동작` (guaranteed behavior) | the yardstick of judgment 1 | 3 to 7 behaviors that can be observed from outside after the merge |
| `## 관련 문서` (related documents) | the way in for whoever follows this code later | links to the design document, tickets, related PRs, incident records, each with why it is related |
| `## 알려진 위험` (known risks) | material for judgment 2 | changes in behavior visible from outside, migration and backward compatibility, performance, what this PR does not cover |
| `## 머지 가능 기준` (merge criteria) | evidence that both judgments are already verified | check items that can be decided before the merge |
| `## 머지 후 확인 (머지를 막지 않음)` (after the merge, not blocking) | what can only be seen after the merge | check items, each with the time it can be seen |

**「해결하려는 문제」.** No implementation method here, only the scope this PR takes. Link the incident or ticket, but do not end on "see the link": give the core in one to three sentences so the reviewer gets the context without leaving the body.

**「보장하려는 동작」.** Write behavior that can be observed from outside, in the form "does X" or "X is guaranteed". 「한 창고의 동기화 실패가 다른 창고의 동기화를 막지 않는다」 is a behavior. 「반복문 안에 continue 를 더함」 is implementation and does not belong here. More than seven is a sign that the PR is too large.

**「관련 문서」.** This section is for the person who lands on the PR from the blame of a line. The background of a decision usually lives in a design document, and the PR is the only path from the code to it, so keep the section even when the reviewer does not need it now. Each link gets one line saying why it is related. When there is no document, say so: 「설계 문서 없음. 운영 중에 찾은 단발 수정」. A ticket that still has work left after this PR is linked without a closing keyword, and its state is checked after the merge: a PR that carried only the issue key once closed its issue when it merged.

**「알려진 위험」.** Raise what the reviewer would ask about before they ask. What is not affected is written too, with the reason: 「기본 동작에는 영향 없음. 새 설정의 기본값이 꺼짐」. For a change that crosses a trust boundary (authentication or authorization, a public API contract, a destructive operation), add a table: callers, the resource and operation protected, the inputs that carry authority (path, query, body, stored values), behavior on failure, old callers. Made before implementing, the table only has to be copied here.

**「머지 가능 기준」.** The checkboxes are a gate: a `[ ]` left at merge time has to mean "do not merge yet". So only items that can be decided before the merge go here: automatic verification (build, tests, lint) and what a person confirms before the merge (a check on staging, a review of the schema diff). `[x]` goes only on an item whose pass was actually seen. A check that has not been run stays `[ ]`.

**「머지 후 확인 (머지를 막지 않음)」.** Items that can be observed only after the merge, such as the production rollout or the next batch run. Mixed into the section above they blur the gate, so they go here. Each item names the time it can be seen; without one it is abandoned. An item that takes more than a day, or that someone else has to check, moves to a ticket and only the link stays: nobody reopens a merged PR, and its boxes stay unchecked.

**When material is missing.** Do not fill a gap with a guess: no invented ticket number, link, check result or time. What does not apply gets 「해당 없음」 and the reason. What is unknown is named in its section together with what is needed to fill it.

## Example

```markdown
## 해결하려는 문제
3월 4일부터 밤마다 도는 창고별 재고 동기화가 한 창고의 오류로 통째로 멈췄다. 나머지 창고의 재고가 갱신되지 않았고, 결과 알림이 오지 않아 이틀 뒤에야 알았다. 원인인 창고 API 의 응답 형식 변경은 다른 PR 에서 고치고 있다. 이 PR 은 같은 종류의 실패가 다시 나도 이 두 가지가 일어나지 않게 한다.

## 보장하려는 동작
1. 한 창고의 동기화 실패가 다른 창고의 동기화를 막지 않는다.
2. 창고마다 결과가 따로 보고된다.
3. 실패가 한 건이라도 있으면 당번이 바로 안다.

## 관련 문서
- [재고 동기화 설계](https://example.com/docs/stock-sync): 창고별로 끊어 돌리기로 한 결정의 배경
- [창고 API 응답 수정 PR](https://example.com/pulls/57): 원인을 고치는 변경
- 연결할 티켓 없음. 운영 중에 찾은 단발 수정이다

## 알려진 위험
- 결과 알림이 하루 1건에서 4건으로 는다. 창고별로 보이는 쪽을 골랐다
- 기본 동작에는 영향 없음. 새 설정 `isolate_failures` 의 기본값이 `false` 다
- 마이그레이션 해당 없음. 저장 구조를 바꾸지 않는다

## 머지 가능 기준
- [x] 빌드, 테스트, 린트 통과
- [x] 스테이징 모의 실행에서 한 창고를 실패시켜도 나머지 3곳이 끝남

## 머지 후 확인 (머지를 막지 않음)
- [ ] 다음 동기화에서 창고 4곳의 결과가 모두 도착 (내일 02:00)
- 창고 API 수정이 배포된 뒤 실패 알림이 0건인지는 [후속 티켓](https://example.com/tickets/431)에서 본다
```

Every box under 「머지 가능 기준」 is `[x]`, so it is visible at once that the PR may merge. What has not been seen yet sits in the section below.

## Before posting: what GitHub will render wrongly

Write the body to a file, lint it, and fix each place it lists.

```bash
python3 scripts/pr_body_lint.py body.md
```

Each hit prints as `<file>:<line>: <kind>: <message>` followed by the source line, and the last line is `찾은 곳 N` or `찾은 곳 없음`. Exit code 1 means something was found, 0 nothing, 2 a file it could not read or a wrong call (`--help` prints the usage and also exits 2). `-` in place of the file reads standard input. If the script cannot be run, check the six kinds below by reading and say that the script did not run.

It looks for places GitHub draws differently from what the author meant. A sentence that comes out struck through or in italics makes the reviewer ask why it was deleted before reading what it says.

- **`물결표` (tilde).** With `6~15분` and `40~55분` in one paragraph, everything between the two tildes is struck through. They pair across lines of the same paragraph. Write `6\~15분`, or spell it out: 「6분에서 15분」. A single tilde renders fine today and breaks when someone edits a line later, so handle every tilde, whatever the count.
- **`밑줄` (underscore).** In `__init__`, `_name_`, `total_`, an underscore at the edge of a word turns into bold or italics once it finds a partner. Underscores only inside a word, as in `order_item_count`, render as written.
- **`별표` (asterisk).** In `src/*/test/*`, `*.log`, `2*3*4`, an asterisk attached to a character turns into italics once paired.
- **`꺾쇠` (angle bracket).** `<owner>/<repo>` and `List<String>` are read as tags and vanish, brackets included.
- **`표` (pipe inside a table).** A `|` inside a value shifts the cells, and cells beyond the header's count are dropped without notice. It splits cells even inside backticks. Write `\|`.
- **`summary` (collapsible block).** Without a blank line right under `</summary>`, the list inside shows as literal text.

Backticks around code identifiers, paths and commands remove the underscore, asterisk and angle-bracket traps, not the table pipe. The script skips code blocks, text in backticks and URLs, and catches only the common shapes, so look at the rendered body once after posting: `gh pr view <number> --web`.

## Posting and editing

Pass the linted file itself.

```bash
gh pr create --title "<title>" --body-file body.md
```

In some repositories `gh pr edit --body-file` fails with the GraphQL error `Projects (classic) is being deprecated`. Edit through REST then.

```bash
jq -Rs '{body: .}' body.md > body.json
gh api -X PATCH repos/<owner>/<repo>/pulls/<number> --input body.json --jq '.body'
```

When the body of an existing PR is edited, it is rewritten into the six sections as well.

## Small PRs

For a PR whose intent is obvious, such as a typo or one line of configuration, each section may shrink to one line. 「해결하려는 문제」 and 「보장하려는 동작」 still get one sentence each, 「머지 가능 기준」 names at least the passing build, and 「머지 후 확인」 with nothing to watch reads 「해당 없음. 머지하면 CI 로 검증이 끝남」.

## As the repository's PR template

When the template people fill by hand (`.github/pull_request_template.md`) and the body an agent writes have different structures, one team's PRs split into two kinds. Make a template with the six titles and, under each, an HTML comment saying what to write.

- Keep items specific to the repository, such as a comment explaining PR commands or deploy checks. Check items move to 「머지 가능 기준」.
- Delete sections that list what changed, such as 「작업 내용」. Left in, the template itself asks for content no judgment uses.
