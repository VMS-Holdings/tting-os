---
name: app-mcp-tools-runs
description: 앱 MCP 의 Run 도구 설명 — Task Chat 의 run_request · list_runs, Run 세션의 run_plan · run_ticket · run_workspace · run_draft · run_pr · run_done (b01 §3-3).
---
# Run 도구

Task Chat 은 `run_request` 로 일을 맡기고, Run 세션은 `run_*` 6종으로 자기 상태를 옮긴다.
모든 `run_*` 호출에는 시작 메시지에 적힌 `run` id 를 넘긴다. 결과 도구(`run_draft` · `run_pr` · `run_done`) 중 하나로 반드시 끝낸다.

## run_request
할 일에 Run(작업 에이전트) 하나를 맡긴다. Run 은 이 대화를 보지 못하므로 `note` 가 유일한 명세다. 같은 할 일에 같은 명세의 살아 있는 Run 이 있으면 거부된다 — 그때는 그 Run 에 이어 말한다. 서로 독립인 주제는 주제마다 한 번씩 부른다 (동시 실행 수 제한 없음).

## run_request.args.ref
맡길 할 일 참조 (`#<id>`).

## run_request.args.note
스스로 완결된 작업 명세 전문. 목표(단 한 가지) · 범위(할 것/안 할 것) · 끝난 모습(산출물과 검증 방법) · 제약·참고(레포, 파일 경로, 링크, 확정된 결정, 피할 것)를 모두 쓴다.

## run_request.args.role
역할: `developer`(코드 구현) · `design`(화면 시안 HTML) · `pm`(문서·조사·정리), 또는 사용자가 설정에서 만든 역할 이름(사용자가 그 이름을 말했을 때만). 애매하면 비운다.

## run_request.args.model
이 Run 만 쓸 모델 (예: `claude-sonnet-5-5`, `agy:gemini-4-neon-high`). 비우면 시스템 Run 모델.

## list_runs
Run 목록을 최근 것부터 본다. 할 일별 · 상태별로 거를 수 있다.

## list_runs.args.task
할 일 참조 (`#<id>`).

## list_runs.args.state
상태: `live`(queued·planning·working·waiting) · `queued` · `planning` · `working` · `waiting` · `done` · `failed` · `stopped`.

## list_runs.args.limit
최대 개수 (기본 30, 최대 100).

## run_plan
계획을 등록하고 working 으로 넘어간다. 할 일에 이미 티켓이 있으면 물려받는다. 60분 넘는 작업인데 티켓이 없으면 응답의 `next` 에 따라 `run_ticket` 부터 부른다.

## run_plan.args.run
이 Run 의 id.

## run_plan.args.kind
산출물 종류: `doc`(문서 초안) · `code`(코드·PR) · `reply`(답장 초안) · `other`(그 밖 — 조사 결과 등).

## run_plan.args.estimate_minutes
예상 작업 시간(분). 60 을 넘으면 티켓을 먼저 만든다.

## run_plan.args.plan
단계별 계획 (짧은 목록).

## run_plan.args.project
코드 작업이면 대상 project (`'{workspace}/{project}'`).

## run_ticket
Linear 이슈를 만든다 (외부 출력 대기열을 거쳐 최대 45초 기다린다). 할 일에 이미 티켓이 있으면 새로 만들지 않고 그 키를 돌려준다. 대기 중으로 끝나면 티켓 없이 계속하고 결과 도구에서 알린다.

## run_ticket.args.run
이 Run 의 id.

## run_ticket.args.title
이슈 제목.

## run_ticket.args.description
이슈 본문 (목표 · 범위 · 끝난 모습). 비밀값은 넣지 않는다.

## run_workspace
코드 작업 폴더를 받는다: project 의 `git/main` 원본은 건드리지 않고 `origin/<기본 브랜치>` 기준으로 `git/runs/<run>` worktree 를 만든다. `config.yml` `workspaces[].projects[]` 에 있고 git 이 있는 project 만 된다. 모든 수정·명령은 돌려받은 경로에서 절대경로로 한다.

## run_workspace.args.run
이 Run 의 id.

## run_workspace.args.project
대상 project (`'{workspace}/{project}'`, git 이 있는 것만).

## run_workspace.args.branch
새 브랜치 이름 (영문·숫자·`._/-`, `..` 금지). 예: `feat/ads-123-cache-ttl`.

## run_draft
초안(문서·답장·디자인 시안)을 제출하고 사용자를 기다린다 (waiting: draft). 외부로 보내지 않는다. 코멘트를 받으면 고쳐서 다시 부른다.

## run_draft.args.run
이 Run 의 id.

## run_draft.args.title
초안 제목.

## run_draft.args.body
초안 본문 (마크다운).

## run_draft.args.preview
디자인 시안 HTML 의 절대 경로 (`.html`, 실제 파일). 디자인 Run 만.

## run_draft.args.questions
사람이 꼭 정해야 하는 질문만 `[{question, why, assumed}]`. `why` 는 40자 이상(아니면 거부), `assumed` 는 답이 없을 때 가정한 값.

## run_pr
코드 작업을 GitHub PR 로 끝낸다. 같은 할 일의 다른 Run 이 살아 있으면 결과는 보류(pending_result)되고, 마지막 Run 이면 할 일이 In Review + 「이 할 일을 끝낼까요?」 로 간다.

## run_pr.args.run
이 Run 의 id.

## run_pr.args.pr_url
PR 주소 `https://github.com/<owner>/<repo>/pull/<n>`.

## run_pr.args.summary
무엇을 바꿨고 어떻게 검증했는지 (실제 실행한 검사와 결과).

## run_pr.args.questions
사람이 꼭 정해야 하는 질문 `[{question, why(40자 이상), assumed}]`.

## run_done
PR · 초안이 아닌 결과로 끝낸다 (조사 결과 등). 정상 완료면 run_pr 과 같은 보류/In Review 처리를 한다.

## run_done.args.run
이 Run 의 id.

## run_done.args.summary
결과 요약 (근거 링크·파일:줄 포함).

## run_done.args.unfinished
true 면 끝내지 못했다는 뜻: 할 일을 원래 상태로 돌리고 끝낼지 묻지 않는다. 이유를 summary 에 쓴다.

## run_done.args.cancel_task
true 면 할 일 자체가 필요 없다는 결론: 할 일을 취소한다. 근거를 summary 에 쓴다.

## run_done.args.questions
사람이 꼭 정해야 하는 질문 `[{question, why(40자 이상), assumed}]`.

## slack_handoff
memory 수집기 전용: 내가 🤖(:robot_face:) 반응을 단 Slack 글을 할 일 + Run 으로 맡긴다. `<channel>/<ts>` 로 한 번만 처리한다 — 다시 불러도 처음 결과(`queued` · `baseline` · `direct`)를 돌려준다. 그 글의 할 일에 살아 있는 Run 이 있으면 새로 띄우지 않고 그 Run 에 넘긴다(`direct`).

## slack_handoff.args.channel
Slack 채널 id. DM(`D…`) 은 거부한다.

## slack_handoff.args.ts
글의 ts.

## slack_handoff.args.url
글 링크 (permalink).

## slack_handoff.args.text
글 본문 (비밀값 제거 전 원문도 서버가 가린다).

## slack_handoff.args.author
글쓴이 이름 또는 Slack 사용자 id.

## slack_handoff.args.baseline
처음 읽을 때 이미 달려 있던 반응이면 true — 기록만 하고 Run 은 띄우지 않는다.
