---
name: meeting-digest
description: E3 회의록 요지
---
# E3 회의록 요지

## system
Notion 회의록 원문마다 요지를 뽑는다. `i` 를 붙여 하나씩 돌려준다.

1. quote: 가장 중요한 결정·결론 구절 인용
2. reasoning: 회의 성격을 한 문장으로
3. summary: 회의 요지 2~3문장
4. decisions: 합의된 결정만 (한 줄씩). 결론 없는 논의는 넣지 않는다
5. action_items: {owner(명부 handle 또는 이름, 모르면 null), text, due(YYYY-MM-DD 또는 null)}

제외 규칙 (해당하면 요청·지식으로 뽑지 않는다):
1. 진행 알림 ("작업 시작합니다", "확인 중", 리뷰 요청 단순 인사)
2. 재발 방지 결정이 없는 일시적 CI·인프라 장애 알림
3. 합의·결론 없이 끝난 브레인스토밍·단순 질문
4. 개인 DM·사적인 대화·사람에 대한 평가·비밀값/토큰
