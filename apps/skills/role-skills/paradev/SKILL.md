---
name: paradev
description: Helps with the Paradev app and the `paradev` command, such as running agents on a schedule or on an event (PR, Slack, Sentry, mail), preparing workspaces and cloud environments, publishing a report as a page the team can comment on, sending feedback to the Paradev team, handing work to several agents, splitting panes, plugins and troubleshooting. Use it only when the work is done with Paradev. Not for cron, GitHub Actions, Docker or web pages unrelated to Paradev.
---

# Paradev

`paradev` 를 찾을 수 없으면 `~/.paradev/bin/paradev` 를 쓴다. 로그인이 풀려 있으면 사용자가 `paradev auth login` 을 한다.

## 자료를 읽고 하는 일

명령 도움말에 없는 함정이 있는 일이다. 시작하기 전에 맞는 파일 하나를 끝까지 읽는다.

| 일 | 읽을 파일 |
|---|---|
| 정해진 시각이나 이벤트마다 에이전트가 저절로 돌게 하기, 그 자동화의 실행 기록 보기와 고치기 | `references/automate.md` |
| 레포의 `.paradev/config.toml` 쓰기. 새 워크스페이스에 의존성 · `.env` · 서버가 없을 때 | `references/setup.md` |
| 클라우드 환경 만들기, 이어서 마무리하기, 변수 넣기, 빌드 | `references/environment.md` |
| HTML 보고서를 링크로 올리기, 같은 링크에 새 판 올리기, 댓글 반영, 볼 사람 바꾸기 | `references/page.md` |
| Paradev 팀에 버그 · 기능 요청 · 의견 보내기 | `references/feedback.md` |

## 도움말로 하는 일

`paradev <명령> --help` 를 보고 바로 한다.

| 일 | 명령 |
|---|---|
| 에이전트에게 일을 나눠 맡기고 챙기기 | `workspaces`, `agents`, `terminals` |
| 에이전트들이 한 일 정리하기 | `snapshot`, `workspaces`, `terminals read`. 읽기만 한다 |
| 창과 탭 나누기, Paradev 브라우저 창 다루기 | `panes`, `browser` |
| 플러그인 설치, 연결된 서비스의 도구 부르기 | `plugins`, `mcp` |
| 안 되거나 이상할 때 | `status`, `auth whoami`, `hosts` |

- 클라우드 워크스페이스가 있는 계정은 `--host` 의 기본값이 클라우드다. 이 컴퓨터의 것을 다룰 때는 `--local` 을 붙인다.
- 다른 AI 도구에 붙일 Paradev MCP 서버의 주소는 `https://api.paradev.com/mcp` 다.
- Paradev 자체를 고쳐 PR 을 낼 때는 그 저장소(`paradevai/paradev`)의 `CONTRIBUTING.md` 를 따른다.
