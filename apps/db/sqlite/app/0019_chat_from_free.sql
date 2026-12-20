-- 일반 대화로 시작했다가 그 대화에서 할 일이 생겨 할 일에 붙은 대화. 일반 대화 목록에도 계속 보인다.
ALTER TABLE chat_sessions ADD COLUMN from_free INTEGER NOT NULL DEFAULT 0;

-- 이미 붙어 버린 대화: 할 일이 생기기 전에 시작한 대화 방은 일반 대화에서 온 것이다
-- (할 일 방은 할 일이 생긴 뒤에야 열린다). 대화 · 메시지는 지우거나 바꾸지 않는다.
UPDATE chat_sessions SET from_free = 1
 WHERE kind = 'app'
   AND task_id IS NOT NULL
   AND EXISTS (
     SELECT 1 FROM items i
      WHERE i.id = chat_sessions.task_id
        AND i.created_at IS NOT NULL
        AND chat_sessions.started_at < i.created_at
   );
