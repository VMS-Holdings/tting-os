---
name: connect-mcp-tools
description: 바깥 에이전트용 MCP(`/mcp/connect`) 도구 설명. Claude Code · Claude Desktop 같은 앱 밖 MCP 클라이언트가 tting-os 의 할 일 · 대화 · Run 을 읽고 움직인다.
---
# 바깥 에이전트 도구

tting-os 는 이 컴퓨터에서 도는 업무 앱이다. 할 일(Task)은 `#<id>` 참조로 부른다. 상태는 `backlog` · `todo` · `in_progress` · `in_review` · `done` · `canceled`. 대화(Chat)는 세션 id, 맡긴 일(Run)은 Run id 로 부른다. Run 은 할 일 하나를 앱 안의 에이전트가 대신 처리하는 실행이다.

## list_tasks
할 일 목록을 최근에 바뀐 것부터 본다. 상태 · 토픽 · 검색어로 거를 수 있다.

## list_tasks.args.status
상태 하나(`backlog` · `todo` · `in_progress` · `in_review` · `done` · `canceled`), 열린 것 전부는 `open`, 비우면 전부.

## list_tasks.args.topic
토픽 거르기 (태그 또는 토픽).

## list_tasks.args.q
제목·본문에 들어 있는 말.

## list_tasks.args.limit
최대 개수 (기본 30, 최대 100).

## get_task
할 일 하나를 자세히 본다: 본문 · 상태 · 레퍼런스 · 댓글(진행 보고) · 살아 있는 Run(`live_runs`) · 지난 Run · 처리 결정. Run 을 맡기기 전에 `live_runs` 에 같은 일이 있는지 먼저 본다.

## get_task.args.ref
할 일 참조 (`#<id>`).

## get_today
Today 보드: 요청 · 확인 · 기다림 수, 칸별(Backlog/Todo/In progress/In review/Done) 카드 최대 20장, 미뤄 둔 할 일, 오늘 스크럼 글.

## create_task
할 일을 새로 만든다. 같은 일이 이미 있는지 `search_all` 로 먼저 확인한다. 제목·본문의 링크는 자동으로 감시 대상이 된다.

## create_task.args.title
제목.

## create_task.args.body
상세 내용 (선택). 비밀값은 저장 전에 가려진다.

## create_task.args.status
처음 상태 (기본 `todo`).

## create_task.args.priority
우선순위 `P0` ~ `P3` (선택).

## create_task.args.due
마감일 `YYYY-MM-DD` (KST, 선택).

## create_task.args.tags
태그 목록 (선택).

## update_task
할 일의 제목 · 본문 · 우선순위 · 마감일 · 태그를 고친다. 준 것만 바뀐다. 상태는 `move_task`, 끝내기는 `report_task(kind=done)`.

## update_task.args.ref
할 일 참조 (`#<id>`).

## update_task.args.title
새 제목.

## update_task.args.body
새 본문.

## update_task.args.priority
`P0` ~ `P3`. 빈 문자열이면 지운다.

## update_task.args.due
`YYYY-MM-DD`. 빈 문자열이면 지운다.

## update_task.args.tags
태그 목록 전체 (주면 통째로 바뀐다).

## move_task
할 일을 다른 칸(상태)으로 옮긴다. 바깥 티켓에 알리며 끝내려면 `report_task(kind=done)` 을 쓴다.

## move_task.args.ref
할 일 참조 (`#<id>`).

## move_task.args.status
옮길 상태.

## decide_task
할 일 처리를 정한다: `tomorrow`(내일 다시) · `date`(그날까지 미룸, `until` 필요) · `today`(오늘 할 일로) · `ignore`(안 함). 되돌리려면 앱에서 한다.

## decide_task.args.ref
할 일 참조 (`#<id>`).

## decide_task.args.action
결정 하나.

## decide_task.args.until
`date` 일 때 다시 볼 날 `YYYY-MM-DD`.

## decide_task.args.reason
이유 (선택, 기록에 남는다).

## report_task
할 일에 진행을 보고한다. 댓글로 남고, 티켓이 연결돼 있으면 그 티켓에도 코멘트가 나간다. `progress` 는 Backlog/Todo 를 In progress 로 옮기고, `blocked` 는 막힘 표시와 본인 알림, `done` 은 할 일을 끝낸다.

## report_task.args.ref
할 일 참조 (`#<id>`).

## report_task.args.kind
`progress` · `blocked` · `done`.

## report_task.args.text
보고 내용 (한두 문장, 결과 링크가 있으면 같이).

## search_all
할 일 · Run · 대화 · 날짜 기록 · 메모를 한 번에 찾는다. 섹션마다 `{ref, title, snippet, route}`.

## search_all.args.q
찾을 말.

## search_all.args.sections
찾을 섹션만 (비우면 전부).

## search_all.args.limit
섹션당 최대 개수.

## list_models
대화에 고를 수 있는 모델 목록(`chat_models`)과 역할별 기본 모델. `create_chat` 의 `model` 은 이 목록에서 고른다.

## list_chats
대화방 목록을 최근 것부터 본다. 각 방에 실행 중인지(`running` · `busy`)와 대기 중인 승인 요청이 붙는다.

## list_chats.args.task
이 할 일(`#<id>`)에 붙은 방만.

## list_chats.args.date
이 날짜(`YYYY-MM-DD`)의 방만.

## list_chats.args.kind
`app`(기본, 사람이 연 대화) · `run`(Run 세션) · `all`.

## list_chats.args.limit
최대 개수 (기본 30, 최대 100).

## get_chat
대화방 하나와 메시지를 본다 (최근 것부터 `limit` 개, 시간순). 더 앞을 보려면 돌려받은 `next_before_seq` 를 `before_seq` 로 준다.

## get_chat.args.session
대화 세션 id.

## get_chat.args.before_seq
이 순번보다 앞의 메시지만.

## get_chat.args.limit
메시지 최대 개수 (기본 30, 최대 100).

## create_chat
대화방을 만든다. 할 일을 주면 그 할 일의 대화방(할 일마다 하나)을 돌려주고, 이미 있으면 그것을 돌려준다.

## create_chat.args.task
붙일 할 일 (`#<id>`, 선택).

## create_chat.args.model
모델 (`list_models` 의 `chat_models` 중 하나). 비우면 기본 대화 모델.

## create_chat.args.title
방 제목 (선택, 비우면 첫 메시지로 정해진다).

## send_chat_message
대화방에 말을 보내고, 기본으로 그 턴의 답이 끝날 때까지 기다려 답 글(`reply`)을 돌려준다. `state` 는 `done` · `approval`(도구 승인을 기다림) · `error` · `running`(제한 시간 안에 안 끝남, 나중에 `get_chat`) · `sent`(기다리지 않음).

## send_chat_message.args.session
대화 세션 id.

## send_chat_message.args.text
보낼 말.

## send_chat_message.args.wait
답을 기다릴지 (기본 true).

## send_chat_message.args.timeout_secs
기다릴 최대 초 (기본 120, 최대 600).

## stop_chat
대화방에서 돌고 있는 응답을 멈춘다.

## stop_chat.args.session
대화 세션 id.

## list_approvals
대화나 Run 이 도구를 쓰려고 기다리는 승인 요청. 방을 주지 않으면 돌고 있는 모든 세션에서 모은다.

## list_approvals.args.session
이 대화 세션만 (선택).

## answer_approval
승인 요청 하나에 답한다. 무엇을 하려는지(`tool` · `input`) 보고, 사용자가 맡긴 범위 안일 때만 허락한다.

## answer_approval.args.session
요청이 나온 세션 id (Run 이면 그 Run 의 세션 id).

## answer_approval.args.request_id
승인 요청 id.

## answer_approval.args.allow
허락하면 true, 거절하면 false.

## list_runs
Run 목록을 최근 것부터 본다.

## list_runs.args.task
이 할 일(`#<id>`)의 Run 만.

## list_runs.args.state
상태 하나(`queued` · `planning` · `working` · `waiting` · `done` · `stopped` · `failed`) 또는 살아 있는 것 전부 `live`.

## list_runs.args.limit
최대 개수 (기본 30, 최대 100).

## get_run
Run 하나의 상태 · 계획 · 결과와 세션 메시지(최근 `limit` 개)를 본다. `busy` 는 지금 응답 중인지.

## get_run.args.run
Run id.

## get_run.args.limit
메시지 최대 개수 (기본 30, 최대 100).

## start_run
할 일에 Run 을 맡긴다. 큐에 들어갔다가 바로 시작한다. 같은 명세의 Run 이 살아 있으면 거부되니 그 Run 에 `reply_run` 으로 이어 말한다.

## start_run.args.task
할 일 참조 (`#<id>`).

## start_run.args.note
작업 명세 전문: 무엇을 · 어디서 · 끝난 모습.

## start_run.args.role
역할 `developer` · `design` · `pm` 또는 설정 → 작업 설계에서 만든 내 역할 이름 (선택).

## start_run.args.model
모델 (선택, 비우면 Run 기본 모델).

## reply_run
Run 에 답하거나 이어서 지시한다. 기다리던 Run 은 다시 돌기 시작한다.

## reply_run.args.run
Run id.

## reply_run.args.text
보낼 말.

## stop_run
Run 을 멈춘다. 할 일은 Run 전 상태로 돌아간다.

## stop_run.args.run
Run id.

## restart_run
멈췄거나 실패했거나 끝난 Run 을 다시 시작한다 (같은 할 일 · 같은 명세).

## restart_run.args.run
Run id.

## accept_run
기다리는(`waiting`) Run 의 초안을 받아들여 끝낸다.

## accept_run.args.run
Run id.

## discard_run
Run 의 결과를 버리고 멈춘다.

## discard_run.args.run
Run id.
