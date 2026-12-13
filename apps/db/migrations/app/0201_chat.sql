-- chat: 대화 세션 · 메시지 (b01 §2 · b05 §4).
CREATE TABLE chat_sessions (
  id                text PRIMARY KEY,
  kind              text NOT NULL CHECK (kind IN ('app', 'terminal', 'run')),
  claude_session_id text NOT NULL UNIQUE,
  task_id           text REFERENCES items (id) ON DELETE SET NULL,
  date              date NOT NULL,
  title             text,
  cwd               text,
  project           text,
  model             text,
  transcript_path   text,
  started_at        timestamptz NOT NULL,
  last_at           timestamptz NOT NULL,
  turns             integer NOT NULL DEFAULT 0,
  cost_usd          numeric(10, 4) NOT NULL DEFAULT 0,
  promises_at       timestamptz,
  done_at           timestamptz,
  deleted_at        timestamptz,
  engine_started    boolean NOT NULL DEFAULT false,
  carry_over        boolean NOT NULL DEFAULT false,
  merged_sent       text[]  NOT NULL DEFAULT '{}'
);
CREATE INDEX chat_sessions_date ON chat_sessions (date DESC, last_at DESC);
CREATE INDEX chat_sessions_task ON chat_sessions (task_id) WHERE task_id IS NOT NULL;

CREATE TABLE chat_messages (
  session_id text NOT NULL REFERENCES chat_sessions (id) ON DELETE CASCADE,
  seq        integer NOT NULL,
  role       text NOT NULL CHECK (role IN ('user', 'assistant', 'tool', 'system')),
  text       text,
  meta       jsonb NOT NULL DEFAULT '{}',
  at         timestamptz NOT NULL,
  PRIMARY KEY (session_id, seq)
);
CREATE INDEX chat_messages_text_trgm ON chat_messages USING gin (text gin_trgm_ops);
