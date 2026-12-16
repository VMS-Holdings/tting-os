-- Task MCP 로 받았지만 할 일인지 모르는 것과 그 판정. 할 일이 된 것은 `items(source, source_id)` 에도 있다.
CREATE TABLE task_intake (
  id          TEXT PRIMARY KEY,
  source      TEXT NOT NULL,
  source_id   TEXT NOT NULL,
  account     TEXT NOT NULL,
  work        TEXT NOT NULL CHECK (json_valid(work)),
  hash        TEXT NOT NULL,
  verdict     TEXT NOT NULL DEFAULT 'pending' CHECK (verdict IN ('pending', 'task', 'not_task', 'unsure')),
  decided_by  TEXT CHECK (decided_by IN ('ai', 'me', 'thread')),
  reason      TEXT,
  received_at INTEGER NOT NULL,
  decided_at  INTEGER,
  seen_at     INTEGER NOT NULL,
  UNIQUE (source, source_id)
) STRICT;

CREATE INDEX task_intake_account ON task_intake (account, verdict, received_at);
