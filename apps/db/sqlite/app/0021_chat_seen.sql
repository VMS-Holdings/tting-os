-- 할 일 대화의 안 읽은 답(「답 옴」). answered_at 은 AI 의 마지막 답이 끝난 때, seen_at 은 내가 그 방을 마지막으로 연 때.
-- answered_at 이 seen_at 보다 뒤면 안 읽은 답이다. 이 열이 생기기 전에 끝난 답은 answered_at 이 비어 있어 읽은 것으로 본다.
ALTER TABLE chat_sessions ADD COLUMN answered_at INTEGER;
ALTER TABLE chat_sessions ADD COLUMN seen_at INTEGER;
