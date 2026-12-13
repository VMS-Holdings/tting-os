---
name: app-mcp-tools-chat
description: 앱 MCP 의 대화 엔진 도구 설명 — authorize (b05 §4-2 AUTHORIZE_TOOL).
---
# 대화 엔진 도구

## authorize
원본(Slack · GitHub · Linear · Notion · Calendar · Mail) 권한이 만료되어 도구가 인증 오류를 낼 때만 부른다. 다시 인가하고, 이 턴이 끝나면 대화 프로세스를 새 권한으로 다시 띄워 이어 간다. 응답이 `pending` 이면 `url` 을 사용자에게 그대로 보여 주고 열어 달라고 한 뒤 턴을 마친다.

## authorize.args.source
다시 인가할 원본: `slack` · `github` · `linear` · `notion` · `calendar` · `mail`.

## authorize.args.account
설정의 계정 이름 (예: `work_linear`). 비우면 그 원본의 첫 계정.
