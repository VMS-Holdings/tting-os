-- runs.name: 하는 일을 짧게 적은 이름. 없으면 화면이 A · B · C 로 부른다. name_due 가 1 이면 이름을 (다시) 지어야 한다.
-- chat_sessions.tell_next: 다음 메시지 앞에 한 번 붙여 AI 에게 알릴 글 (고친 Run 목표).
ALTER TABLE runs ADD COLUMN name TEXT;
ALTER TABLE runs ADD COLUMN name_due INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chat_sessions ADD COLUMN tell_next TEXT;
