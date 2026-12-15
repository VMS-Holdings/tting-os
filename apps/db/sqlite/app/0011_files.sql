-- 할 일 · 대화에 붙인 파일. 내용은 data/files/{id}/{name} 에 둔다. 할 일도 대화도 없는 줄은 아직 보내지 않은 첨부다(하루 뒤 치운다).
CREATE TABLE files (
  id         TEXT PRIMARY KEY,
  task_id    TEXT REFERENCES items (id) ON DELETE SET NULL,
  session_id TEXT REFERENCES chat_sessions (id) ON DELETE SET NULL,
  name       TEXT NOT NULL,
  mime       TEXT NOT NULL,
  size       INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX files_task ON files (task_id) WHERE task_id IS NOT NULL;
CREATE INDEX files_session ON files (session_id) WHERE session_id IS NOT NULL;
