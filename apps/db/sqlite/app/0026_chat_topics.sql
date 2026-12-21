-- 일반 대화를 묶는 주제, 맡긴 일(하위 대화), 끊긴 답, 대화가 만든 파일 (TNG-5553).
CREATE TABLE chat_topics (
  id         TEXT PRIMARY KEY,
  workspace  TEXT,
  title      TEXT NOT NULL,
  -- 패인 배치 트리(JSON). 화면만 읽는다
  layout     TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT;

ALTER TABLE chat_sessions ADD COLUMN topic_id TEXT REFERENCES chat_topics (id) ON DELETE SET NULL;
ALTER TABLE chat_sessions ADD COLUMN parent_session_id TEXT REFERENCES chat_sessions (id) ON DELETE SET NULL;
ALTER TABLE chat_sessions ADD COLUMN role TEXT;
-- 맡긴 일의 답을 부모 대화에 전한 때
ALTER TABLE chat_sessions ADD COLUMN reported_at INTEGER;
CREATE INDEX chat_sessions_topic ON chat_sessions (topic_id) WHERE topic_id IS NOT NULL;
CREATE INDEX chat_sessions_parent ON chat_sessions (parent_session_id) WHERE parent_session_id IS NOT NULL;

-- 답을 쓰는 동안만 turn_started_at 이 차 있다. 켤 때 남아 있으면 앱이 꺼져 끊긴 답이고, draft 는 그때까지 쓰던 문단이다.
ALTER TABLE chat_sessions ADD COLUMN turn_started_at INTEGER;
-- 답하고 있거나 끊긴 턴이 답하던 말의 순번. 이 번호부터의 내 말은 아직 답을 다 받지 못했다
ALTER TABLE chat_sessions ADD COLUMN turn_seq INTEGER;
ALTER TABLE chat_sessions ADD COLUMN draft TEXT;
ALTER TABLE chat_sessions ADD COLUMN interrupted_at INTEGER;
ALTER TABLE chat_sessions ADD COLUMN resumes INTEGER NOT NULL DEFAULT 0;
-- 마지막 답이 오류(사용 한도 등)로 끝났다
ALTER TABLE chat_sessions ADD COLUMN answer_failed INTEGER NOT NULL DEFAULT 0;

-- 일반 대화도 안 읽은 답을 보인다. 이미 끝난 답은 읽은 것으로 둔다.
UPDATE chat_sessions SET seen_at = answered_at WHERE task_id IS NULL AND answered_at IS NOT NULL;

-- 대화(일반 · 할 일 · Run)가 만든 파일. 코멘트를 다는 할 일의 결과물(previews)은 여기서 가져간다.
CREATE TABLE chat_files (
  id         TEXT PRIMARY KEY,
  session_id TEXT NOT NULL REFERENCES chat_sessions (id) ON DELETE CASCADE,
  path       TEXT NOT NULL,
  kind       TEXT NOT NULL CHECK (kind IN ('doc', 'html', 'pdf', 'image', 'code', 'other')),
  -- 이 대화가 새로 만든 파일이면 1, 있던 파일을 고쳤으면 0
  created    INTEGER NOT NULL DEFAULT 0,
  -- 처음 쓴 도구 줄의 순번. 작업 폴더의 git 변경에서 찾았으면 비어 있다
  seq        INTEGER,
  created_at INTEGER NOT NULL,
  UNIQUE (session_id, path)
) STRICT;

-- 작업 현황에서 본 예약 실행과 Run. 지난 것은 본 것으로 둔다.
ALTER TABLE batch_job_runs ADD COLUMN seen_at INTEGER;
UPDATE batch_job_runs SET seen_at = finished_at WHERE finished_at IS NOT NULL;
UPDATE runs SET seen_at = finished_at WHERE finished_at IS NOT NULL AND pending_result = 0;
