# Handover stages 7, 9 and 10: writing the pages, checking people, exporting

## Readers

The `인수인계` page is written for the colleague who takes the work over: someone who may know the project names, but not why things were built this way, how far the work got or what is at risk. The `성과와 한 일` page is read by the person and their manager. When the two pages have different readers, say on the top page that the achievements page may be shared with a different audience than the handover page.

## Pages

One top page, with the pages below under it. The top page is titled `<이름>의 업무 정리와 인수인계 (<시작일> ~ <마지막 날>)` (name, first day, last day) and says in two or three sentences what the document is and which pages it has.

| Page | Draft file | Main material |
|---|---|---|
| `한눈에 보기` (at a glance) | `draft/00-overview.md` | the outline's role, key contributions and project map; `interview/qa.md` |
| `성과와 한 일` (achievements and work) | `draft/01-achievements.md` | the outline's key contributions; the project stories; numbers from `index/overview.json` |
| `팀에서의 역할` (role in the team) | `draft/02-role.md` | the outline's role; `actor: team` cards; `helped` cards; the number of reviews and of automated runs |
| `인수인계` (handover) | `draft/03-handover.md` | the outline's handover priorities; remaining work from the stories; `in_progress` cards; open issues; the person's answers |
| `생각과 고민` (thinking and concerns) | `draft/04-thinking.md` | lessons and concerns from the stories; `decided`, `abandoned` and `proposed` cards |
| `출처 색인` (source index) | `draft/05-sources.md` | `index/overview.json` |
| `일하던 환경` (working setup) | `draft/06-setup.md` | cards about setting up tools and environments; the number of automated runs |
| `프로젝트 명세` (project specs) | `draft/07-projects.md`, `draft/projects/<name>.md` | "Project specs" below |

### `한눈에 보기`

It fits on one screen: one table and three or four paragraphs.

- The role held, in two or three sentences.
- 3 to 5 key contributions, one or two sentences each.
- The project table, with the columns `프로젝트 | 한 일 | 상태 | 이어받을 사람 | 자세히 보기` (project, work done, state, successor, details).
- A checklist of what has to be dealt with before leaving: transfers of access, reviews in progress, meetings the person organises.
- One paragraph on how the document was made: sources read, the period, how private content was filtered.
- When questions are unanswered: their number and the location of `interview/qa.md`, at the very top.

### `성과와 한 일`

One subheading per key contribution. Under it, the related project stories as background, work done, result, evidence.

- Work done: per workstream, what was built and what was decided, in order of time.
- Result: only numbers that stand in `index/overview.json` or in the `outcome` of a card.
- Evidence: 3 to 5 representative links.
- Group by system and feature for an engineer, by problem and decision for a product manager, by screen and research for a designer, by question and metric for an analyst.

### `팀에서의 역할`

- The team's goals and the person's share in them. `actor: team` cards are background here and nothing more.
- The area mainly held, and what colleagues came to ask. The evidence is the threads in which the person was mentioned, and `helped` cards.
- The list of internal tools, automations and documents the person made.
- The number of reviews and the repositories mostly reviewed. Left out for someone who does not use a code repository.
- Where there were automated runs: which evaluation or batch was run how many times.

### `인수인계`

Written in the most detail. Every item the person's role has to hand over (`references/handover-roles.md`) is a subheading here; an item without evidence stays, marked 「본인 확인 필요」.

- The table of work in progress, with the columns `일 | 현재 상태 | 다음 할 일 | 막힌 것 | 관련 링크 | 이어받을 사람` (work, current state, next step, what blocks it, links, successor). Its rows come from cards whose `status` is `in_progress` or whose `next` is filled, and from open issues. A successor who is not decided reads 「이어받을 사람 미정」.
- Systems and things owned: repositories, services, deploy pipelines, scheduled jobs, dashboards and bots the person built or runs, and where shared accounts and keys are kept. For a key, write where it is kept and who can change it, not its value. A key or access tied to the person's own account stops working when that account is closed: say what would stop, and that it has to be replaced before the last day.
- Procedures for operations done often. Commands or requests repeated across sessions are the candidates.
- Recurring events to take over: title, cadence and number of attendees of each one the person organises.
- A table of whom to ask: the topic and the person who knows it, from the `people` of the cards.
- A document map: per project, the document to read first, with its link.
- Known problems and risks, from `blocked` cards and the person's answers.

### `생각과 고민`

- Decision records. Per decision: what was decided, which alternatives were weighed, why this one was chosen, and how the person would decide now.
- What was tried and dropped, and why.
- What the person wanted to do and could not.
- Words for the successor: the person's answer, kept close to their own way of speaking.

### `출처 색인`

- A table of the sources read, with counts and period.
- The number of fragments filtered out (private, HR-sensitive, noise) and of masked secrets. No content.
- Evidence that has no link (session cards) is listed here by `card_id`, date and session title.
- Sources that were not read, with the reason, split into 「쓰지 않음」 ("not used") and 「연결 안 됨」 ("not connected").

### `일하던 환경`

So that the successor can start in the same setup: the tools mainly used, the services connected, scheduled runs, and ways of working that were repeated. With nothing to write, keep the page with a single line.

## Project specs

The `인수인계` page covers what has to be taken over now. A spec covers what the project is and how it was built: after reading that page alone, someone new can explain its purpose, the features built, the structure and the current state.

- A project gets a spec when it has ten or more `actor: me` cards and is on the outline's project map. A project with only a few cards, or without material to write features and decisions from, gets a one-line summary and its span in `draft/07-projects.md`. Bundles that are not projects, such as environment setup or a team channel, are left out.
- Keep the order and the section names below. A section without evidence is dropped whole, and so is a row of the first table without evidence.

```markdown
<시작일> ~ <마지막 날> · <무엇을 만들었고 지금 어디까지 왔는지 한 문장>

| 항목 | 내용 |
|---|---|
| 상태 | <운영 중, 완료, 중단> |
| 내 역할 | <본인의 몫> |
| 함께한 사람 | <맡은 부분과 함께> |
| 코드와 서비스 | <저장소, 배포 단위, 주소> |
| 이슈 | <프로젝트나 상위 이슈의 링크> |

## 배경과 문제
## 목표
## 사용자와 쓰는 장면
## 만든 것
## 하지 않은 것
## 구조와 기술 결정
## 진행 과정
## 결과
## 남은 일과 열린 질문
## 참고
```

The first line is the span and one sentence on what was built and where it stands. The table rows are state (in operation, finished, stopped), the person's role, the people worked with and their parts, code and services (repository, deploy unit, address) and the issue link. The sections are background and problem, goals, users and situations of use, what was built, what was not done, structure and technical decisions, course of the work, result, remaining work and open questions, references.

- Where a feature exists but its rules of behaviour are not in the cards, write its name and one line of description, marked 「본인 확인 필요」.
- Parts the team or someone else built are described when the project cannot be explained without them, with who held them. They are not written as if the person built them.
- 「만든 것」 groups the work into 3 to 8 features a user would recognise, not into screens or commits. 「진행 과정」 groups the workstreams by date into 3 to 5 steps, not into a day-by-day log.
- The span runs from the earliest to the latest date of the `actor: me` cards, cut to the period. Dates of team-context cards or of the person's answer cards do not stretch it.
- An evidence link goes right below the sentence it supports. Evidence without a link is not attached.
- 「남은 일과 열린 질문」 is a short list that points to the project's section on the `인수인계` page.
- The list page `draft/07-projects.md` is written after all specs, and each span is copied from the first line of its spec. Written earlier, the spans in the two places come apart.

## Writing standard

- The body is the sentences of the outline and the project stories, polished. It is not a list of cards. One project takes about ten sentences; day-by-day work logs and lists of change requests go down into the source index or a collapsed block.
- Content needed on several pages is written in one place and linked from the others.
- Write complete sentences. Do not shorten them with noun endings such as 「~함」, with arrows or with dashes.
- A term or an internal tool name a newcomer would not know is explained once, where it first appears.
- A paragraph carries two or three evidence links at most. The rest go into a collapsed block.
- People are written as in `synthesis/names.md`, the same on every page.
- A link to another page is a plain sentence in the draft. It is filled in after export, when the pages have addresses.

## Stage 9: lines that mention people

- Collect every line of the draft that holds a person's name into `review/people.md`. Show spellings that differ from `names.md` separately.
- Rewrite sentences that evaluate another person or reveal personal circumstances, and bring the spellings in line.
- Ask the person to check this file and the `draft/` folder, and work their changes in.

## Stage 10: export

- Where no export destination is connected, stop at `draft/` and report its path.
- Create the pages in a place only the person can see, and change nothing else there.
- Upload the draft files as they are. Do not rewrite sentences while uploading.
- Split a long body at subheadings, at about 20,000 characters. The handover page alone can exceed 40,000.
- After each upload, read the page back and compare it with the draft. Do not retype what was read back: characters change on the way and the comparison means nothing. Save the tool's output straight to a file and compare that file with the draft. Where they differ, fix that part and compare again.
- Form that the document tool changes on saving (how bold is written, the encoding of links, the form of mentions) is passed when the content is the same. Two lists merged into one by a difference in blank lines do not show in the comparison, so look at the page once on screen.
- Record every page in `publish/pages.json` as `{"url": …, "title": …, "verified": true}`. When the upload is divided among agents, each writes `publish/parts/<page>.json`, and the parts are merged at the end.
- When all pages are up, fill in the links between pages and compare those pages again.
- On a rerun, read `publish/pages.json` and update the existing pages instead of creating new ones. Continue only with the pages that lack `verified: true`.
