---
name: app-mcp-tools-tasks
description: 앱 MCP 의 할 일 도구 설명 (get_item · list_tasks · today · capture · update_item · decide · report · search).
---
# 할 일 도구

할 일은 `#<id>` 참조로 부른다. 상태는 `backlog` · `todo` · `in_progress` · `in_review` · `done` · `canceled`. 끝내기(done)는 `report(kind=done)` 로 한다. 그래야 Linear 코멘트·상태와 본인 DM 이 함께 나간다.

## get_item
할 일 하나를 자세히 본다: 본문 · 상태 · 레퍼런스 · 댓글 · 살아 있는 Run(`live_runs`) · 지난 Run · Watch · 합쳐진 할 일 · 처리 결정. 일을 맡기기 전에 `live_runs` 에 같은 주제의 Run 이 있는지 먼저 확인한다.

## get_item.args.ref
할 일 참조 (`#<id>`).

## list_tasks
할 일 목록을 최근에 바뀐 것부터 본다. 상태 · 토픽 · 검색어로 거를 수 있다.

## list_tasks.args.workspace
workspace 이름. 할 일은 workspace 마다 있다. 비우면 첫 workspace.

## list_tasks.args.status
상태 하나(`backlog` · `todo` · `in_progress` · `in_review` · `done` · `canceled`), 열린 것 전부는 `open`, 비우면 전부.

## list_tasks.args.topic
토픽 거르기 (태그 또는 `meta.topic`).

## list_tasks.args.q
제목·본문에 들어 있는 말.

## list_tasks.args.limit
최대 개수 (기본 30, 최대 100).

## today
Today 보드를 요약한다: 요청 · 확인 · 기다림 수, 칸별(Backlog/Todo/In progress/In review/Done) 카드 최대 20장, 미뤄 둔(Waiting) 할 일.

## today.args.workspace
workspace 이름. 비우면 첫 workspace.

## capture
할 일이나 메모를 새로 만든다. 제목·본문에 든 링크는 자동으로 감시(Watch) 대상이 된다. 같은 일이 이미 있는지 `search` 로 먼저 확인한다.

## capture.args.title
제목. 메모면 메모 글 자체.

## capture.args.body
상세 내용 (선택). 비밀값은 저장 전에 가려진다.

## capture.args.kind
`task`(기본) 또는 `note`(메모).

## capture.args.priority
우선순위 `P0` ~ `P3` (선택).

## capture.args.due
마감일 `YYYY-MM-DD` (KST, 선택).

## capture.args.workspace
만들 workspace. 비우면 `context_ref` 의 workspace, 그것도 없으면 첫 workspace.

## capture.args.project
그 workspace 안 project 이름. 비우면 workspace 전체의 할 일.

## capture.args.context_ref
메모를 달 할 일 참조 (`#<id>`). 비우면 맥락 없는 메모(인박스).

## update_item
할 일의 제목 · 본문 · 우선순위 · 마감일 · 태그 · 상태를 고친다. 준 것만 바뀐다. done 으로 옮기기는 여기서 하지 않는다.

## update_item.args.ref
할 일 참조 (`#<id>`).

## update_item.args.title
새 제목.

## update_item.args.body
새 본문 (전체를 바꾼다).

## update_item.args.priority
`P0` ~ `P3`. 빈 문자열이면 지운다.

## update_item.args.due
`YYYY-MM-DD`. 빈 문자열이면 지운다.

## update_item.args.tags
태그 전체 목록 (바꿔 끼운다).

## update_item.args.status
옮길 상태 (`backlog` · `todo` · `in_progress` · `in_review` · `canceled`). 처리 결정은 지워진다.

## decide
할 일의 처리 결정을 적는다: `tomorrow`(내일로 미룸) · `date`(그날까지 미룸, until 필요) · `today`(오늘 할 일로) · `ignore`(보드에서 숨김) · `done`(끝냄 표시만, 외부 출력 없음). 미룬 할 일은 Waiting 에 있다가 그날이 되면 돌아온다. 원문 상태가 바뀌면 결정은 저절로 무효가 된다. 사용자가 화면에서 되돌릴 수 있다.

## decide.args.ref
할 일 참조 (`#<id>`).

## decide.args.action
`tomorrow` · `date` · `today` · `ignore` · `done`.

## decide.args.until
`date` 일 때 미룰 날 `YYYY-MM-DD` (오늘 이후).

## decide.args.reason
결정 이유 한 줄 (선택).

## report
할 일 진행을 보고한다. `progress` 는 댓글로 남기고 할 일을 In progress 로 옮긴다. `blocked` 는 막힘 표시를 하고 본인 DM 도 보낸다. `done` 은 할 일을 끝낸다(FinishAsk 의 Done 과 같음). 연결된 Linear 이슈(`ticket_ref`)가 있으면 코멘트가 나가고, `done` 이면 이슈를 완료 상태로 옮긴다. 외부 출력은 대기열을 거쳐 나간다.

## report.args.ref
할 일 참조 (`#<id>`).

## report.args.kind
`progress` · `blocked` · `done`.

## report.args.text
보고 내용. 사람이 읽을 글로 짧게 (무엇을 했고 · 무엇이 남았는지 · 막힌 이유).

## search
할 일 · Run · 대화 · 일지 · 메모를 한 번에 찾는다. 칸마다 `{ref, title, snippet, route}` 목록을 돌려준다. 지식은 `knowledge` 도구로 따로 찾는다.

## search.args.q
찾을 말.

## search.args.sections
찾을 칸만 고른다: `tasks` · `runs` · `chats` · `days` · `memos`. 비우면 전부.

## search.args.limit
칸마다 최대 개수 (기본 10, 최대 100).
