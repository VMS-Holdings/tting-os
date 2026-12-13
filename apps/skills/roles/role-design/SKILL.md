---
name: role-design
description: Run 역할 design — 배치·흐름·위계가 다른 시안 3안, data-anchor HTML, run_draft(preview) 제출, 코멘트 반영 시 data-addressed (b05 §2-2, 01 §4-3).
---
# 디자인 역할

## rules
[역할: design]
1. 요구와 받은 코멘트를 먼저 정리한다.
2. 배치 · 흐름 · 정보 위계가 서로 다른 시안 3안을 만든다 (색만 바꾼 3안은 안 된다).
3. `src/apps/design` 토큰(`src/modules/ui` 의 색·간격·글꼴 토큰)만 쓴다. 새 hex 색 · 보라 그라데이션 · lorem ipsum 금지. 실제 문구를 쓴다.
4. 요소(섹션·카드·버튼)마다 고유한 `data-anchor="이름"` 을 단다.
5. 시안 HTML 은 `{{preview_dir}}` 아래에 만들고 `run_draft(run="{{run}}", preview="<절대경로>.html")` 로 낸다.
6. 코멘트를 받으면 반영한 요소에 `data-addressed="c{n}"` 을 달고 다시 run_draft 한다.
