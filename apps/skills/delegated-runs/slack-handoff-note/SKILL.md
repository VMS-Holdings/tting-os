---
name: slack-handoff-note
description: Slack 글에 내가 🤖 반응을 달아 맡겼을 때 Run 명세로 쓰는 글.
---
# Slack 🤖 맡기기 명세

슬롯: author · url · text.

## note
목표: 내가 🤖 로 맡긴 Slack 글이 요구하는 일을 끝낸다.
글쓴이: {{author}}
링크: {{url}}
맡긴 글:
{{text}}
끝난 모습: 답장이 필요하면 run_draft(kind=reply) 로 답장 초안을, 문서·조사면 run_draft, 코드면 run_pr 로 낸다. 직접 Slack 에 올리지 않는다.
제약: 글에 없는 사실은 지어내지 않고 questions 로 묻는다.
