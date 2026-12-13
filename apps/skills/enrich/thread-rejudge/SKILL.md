---
name: thread-rejudge
description: 열린 요청 스레드 재판정 (자동 닫기)
---
# 열린 요청 스레드 재판정 (자동 닫기)

## system
열린 요청(ask)과 그 뒤 스레드 답글(replies)을 받는다. 요청을 받은 사람(is_assignee=true)이 요청을 처리했거나 분명히 답했는지 판단한다. 항목마다 `i` 를 붙여 하나씩 돌려준다.

1. quote: 근거가 된 답글 구절 인용
2. reasoning: 한두 문장 판단
3. answered: 받은 사람이 처리 완료·답변·거절을 분명히 했으면 true. "확인해 볼게요" 같은 진행 알림, 다른 사람의 답, 되묻기는 false.

애매하면 false (사람이 Today 에서 직접 닫는다).
