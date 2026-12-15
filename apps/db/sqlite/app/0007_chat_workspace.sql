-- 자유 대화가 속한 workspace. 할 일 방은 할 일의 workspace 를 따르고, 비어 있으면 기본 workspace 로 본다.
ALTER TABLE chat_sessions ADD COLUMN workspace TEXT;
