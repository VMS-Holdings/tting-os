-- 보낼 메일(target = mail)도 outputs 를 지난다. CHECK 는 바꿀 수 없어 표를 옮겨 담는다.
CREATE TABLE outputs_new (
  id              TEXT PRIMARY KEY,
  target          TEXT NOT NULL CHECK (target IN ('linear', 'slack', 'mail')),
  kind            TEXT NOT NULL,
  task_id         TEXT REFERENCES items (id) ON DELETE SET NULL,
  run_id          TEXT,
  account         TEXT,
  payload         TEXT NOT NULL,
  state           TEXT NOT NULL DEFAULT 'queued' CHECK (state IN ('held', 'queued', 'sending', 'sent', 'failed', 'canceled')),
  idempotency_key TEXT NOT NULL UNIQUE,
  attempts        INTEGER NOT NULL DEFAULT 0,
  last_error      TEXT,
  result          TEXT,
  created_at      INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  sent_at         INTEGER,
  facts_at        INTEGER
) STRICT;
INSERT INTO outputs_new (id, target, kind, task_id, run_id, account, payload, state, idempotency_key, attempts, last_error, result, created_at, sent_at, facts_at)
  SELECT id, target, kind, task_id, run_id, account, payload, state, idempotency_key, attempts, last_error, result, created_at, sent_at, facts_at FROM outputs;
DROP TABLE outputs;
ALTER TABLE outputs_new RENAME TO outputs;
CREATE INDEX outputs_queued ON outputs (created_at) WHERE state = 'queued';
CREATE INDEX outputs_target ON outputs (target, created_at);

-- 할 일에 붙은 메일을 보내면 활동 기록에 mail 로 남긴다.
CREATE TABLE item_activity_new (
  seq     INTEGER PRIMARY KEY AUTOINCREMENT,
  item_id TEXT NOT NULL,
  action  TEXT NOT NULL CHECK (action IN ('create', 'update', 'move', 'decide', 'undo', 'finish', 'delete', 'report', 'memo', 'mail')),
  actor   TEXT NOT NULL,
  origin  TEXT CHECK (origin IS NULL OR origin IN ('screen', 'process')),
  detail  TEXT NOT NULL DEFAULT '{}',
  at      INTEGER NOT NULL
) STRICT;
INSERT INTO item_activity_new (seq, item_id, action, actor, origin, detail, at)
  SELECT seq, item_id, action, actor, origin, detail, at FROM item_activity;
DROP TABLE item_activity;
ALTER TABLE item_activity_new RENAME TO item_activity;
CREATE INDEX item_activity_item ON item_activity (item_id, seq);
