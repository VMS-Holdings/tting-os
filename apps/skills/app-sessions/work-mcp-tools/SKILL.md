---
name: work-mcp-tools
description: Work Delegation MCP(`/mcp/work`, `/mcp` 에도 노출) 9개 도구 설명. 외부 에이전트가 tting-os 의 Run·Chat·Task 를 보고 움직이고, Claude 세션을 Antigravity 로 이월한다 (b05 §4-5).
---
# Work Delegation 도구

같은 동작이 RPC `work.<이름>` · CLI `tting-os work ...` · REST `POST /api/v1/work/<이름>` 으로도 있다.

## work_overview
한 번에 보는 스냅샷: 시스템 모델 · 실행 중인 엔진 프로세스 · 살아 있는 Run · 최근 대화방 · 열린 할 일.

## work_inspect
할 일(`#id`) · Run id · 대화 세션 id 중 하나를 자세히 본다 (메시지 포함). `trace` 를 주면 그 도구 단계의 상세도 붙인다.

## work_inspect.args.target
`#<task_id>` · Run id · 세션 id.

## work_inspect.args.trace
펼쳐 볼 도구 단계 id (선택).

## work_inspect.args.limit
메시지 최대 개수.

## work_trace
Claude 도구 단계 하나의 상세 (diff 400줄 상한 · 명령과 출력 · MCP 입력과 결과). 비밀은 가린다.

## work_trace.args.session
대화 세션 id.

## work_trace.args.tool_id
도구 단계 id (`toolu_...`).

## work_engine
시스템 Run 모델(`models.run`)을 보거나 바꾼다. 빈 값으로 set 하면 대화 모델을 따른다.

## work_engine.args.action
`get` 또는 `set`.

## work_engine.args.model
set 할 모델 (`claude-...` 또는 `agy:<id>`).

## work_handoff
진행 중이거나 멈춘 Run/대화를 다른 엔진으로 넘긴다: 안전하게 끊고 → 대화·도구 진행 기록을 이월 기록으로 만들고 → 모델을 바꿔 새 엔진 세션에서 이어 간다.

## work_handoff.args.target
Run id 또는 대화 세션 id.

## work_handoff.args.model
넘길 모델 (보통 `agy:<id>`).

## work_run_control
Run 제어: `list` · `of_task` · `start` · `reply` · `stop` · `restart` · `restart_session` · `approve` · `accept` · `discard`.

## work_run_control.args.action
할 동작.

## work_run_control.args.run
대상 Run id (reply·stop·restart·restart_session·approve·accept·discard).

## work_run_control.args.task
할 일 참조 (`of_task` · `start`).

## work_run_control.args.text
보낼 말 (`reply`).

## work_run_control.args.note
작업 명세 전문 (`start`).

## work_run_control.args.role
역할 (`start`): developer · design · pm 또는 설정의 내 역할 이름.

## work_run_control.args.model
모델 (`start`).

## work_run_control.args.state
상태 거르기 (`list`).

## work_run_control.args.request_id
승인 요청 id (`approve`).

## work_run_control.args.allow
허락 여부 (`approve`, 기본 true).

## work_run_control.args.limit
최대 개수 (`list`).

## work_chat_control
대화 제어: `rooms` · `processes` · `create` · `room_of_task` · `send` · `stop` · `approve` · `set_model` · `set_done`.

## work_chat_control.args.action
할 동작.

## work_chat_control.args.session
대상 대화 세션 id.

## work_chat_control.args.task
할 일 참조 (`create` · `room_of_task`).

## work_chat_control.args.text
보낼 말 (`send`).

## work_chat_control.args.model
모델 (`create` · `set_model`). 대화가 시작된 방은 같은 엔진 모델로만 바뀐다.

## work_chat_control.args.title
방 제목 (`create`).

## work_chat_control.args.request_id
승인 요청 id (`approve`).

## work_chat_control.args.allow
허락 여부 (`approve`).

## work_chat_control.args.done
Done 묶음으로 내릴지 (`set_done`).

## work_chat_control.args.limit
최대 개수 (`rooms`).

## work_task_board
Tasks 보드 전체 (backlog · todo · in_progress · in_review 칸별).

## work_call
탈출구: 임의의 `/agent/call` RPC 하나를 부른다 (예: `app.item`, `knowledge.search`).

## work_call.args.method
RPC 이름 (`group.method`).

## work_call.args.args
RPC 인자 (snake_case JSON).
