---
name: app-mcp-tools-outputs
description: 앱 MCP 의 외부 출력 도구 설명 (queue_output · list_outputs). 외부 쓰기는 이 관문 하나뿐이다.
---
# 외부 출력 도구

외부(Linear · Slack)에 쓰는 길은 outputs 대기열 하나뿐이다. 허용되는 것은 Linear 이슈 만들기 · 코멘트 · 리뷰/완료 상태, Slack 본인 DM 뿐이다. 채널 쓰기 · 타인 DM · Notion 쓰기 · GitHub 코멘트는 거부된다.

## queue_output
외부 출력 하나를 발송 대기열에 넣는다 (사용자 승인 카드가 먼저 뜬다). 5초 루프가 허용목록 · 속도제한(분당 20건, 이슈당 5건) · 대상 이슈 상태 재확인을 거쳐 보낸다. 대상 이슈가 이미 닫혔으면 보내지 않고 취소한 뒤 본인 DM 으로 알린다. config `outputs.enabled` 가 false 면 쌓아 두기만 한다.

## queue_output.args.kind
출력 종류. `linear_create`(이슈 만들기) · `linear_comment`(이슈 코멘트) · `linear_state`(이슈를 review 또는 done 으로) · `slack_dm`(본인에게 DM).

## queue_output.args.payload
종류별 내용. linear_create: `{title, description?, team?}` · linear_comment: `{issue_id, body}` · linear_state: `{issue_id, state: "review"|"done"}` · slack_dm: `{text}`. issue_id 는 `AD-123` 같은 식별자.

## queue_output.args.task
관련 할 일 참조 (`#<id>`). 없으면 비운다.

## queue_output.args.hold
true 면 보내지 않고 보류(held)로 둔다. 사용자가 화면에서 풀어야 나간다.

## list_outputs
외부 출력 대기열을 최근 것부터 본다. 상태별로 거를 수 있다.

## list_outputs.args.state
상태 거르기: `held` · `queued` · `sending` · `sent` · `failed` · `canceled`.

## list_outputs.args.limit
최대 건수 (기본 30, 최대 100).
