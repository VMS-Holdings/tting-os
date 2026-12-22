-- `duplicate` 판정이 생기기 전에 대체로 판정돼 사람을 기다리던 것은 판정 모델이 다시 본다.
-- 저장된 지식을 다시 적은 것이면 묻지 않고 보관되고, 정말 바꾸는 것이면 다시 사람에게 온다.
UPDATE knowledge_checks SET verdict = 'pending', stage = 2, reason = NULL, confidence = NULL
 WHERE state = 'open' AND stage = 3 AND verdict = 'supersede' AND confidence IS NOT NULL;
