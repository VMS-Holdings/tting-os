-- 출처: Postgres `memory` DB (migrations/memory 0101~0103) + `kg` DB 중 파생이 아닌 표 (nodes · edges · bundles · kg_embeddings 는 index/ 로).

CREATE TABLE outbox (
  seq        INTEGER PRIMARY KEY AUTOINCREMENT,
  table_name TEXT NOT NULL,
  row_key    TEXT NOT NULL,
  op         TEXT NOT NULL CHECK (op IN ('upsert', 'delete')),
  at         INTEGER NOT NULL
) STRICT;

CREATE TABLE items (
  seq          INTEGER PRIMARY KEY,
  id           TEXT NOT NULL UNIQUE,
  kind         TEXT NOT NULL,
  title        TEXT,
  body         TEXT,
  source       TEXT NOT NULL,
  source_id    TEXT NOT NULL,
  account      TEXT,
  url          TEXT,
  status       TEXT,
  priority     TEXT,
  due          TEXT,
  tier         TEXT,
  tags         TEXT NOT NULL DEFAULT '[]',
  meta         TEXT NOT NULL DEFAULT '{}',
  content_hash TEXT,
  created_at   INTEGER,
  updated_at   INTEGER,
  done_at      INTEGER,
  observed_at  INTEGER,
  invalid_at   INTEGER,
  inserted_at  INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  thread_key   TEXT GENERATED ALWAYS AS (meta ->> '$.thread_key') VIRTUAL,
  channel_id   TEXT GENERATED ALWAYS AS (meta ->> '$.channel_id') VIRTUAL,
  UNIQUE (source, source_id)
) STRICT;
CREATE INDEX items_kind ON items (kind, source);
-- tags 는 serde_json 이 공백 없이 쓴 JSON 배열이라 '"ask"' 글자로 찾는다 (부분 인덱스에는 하위 질의를 쓸 수 없다).
CREATE UNIQUE INDEX items_open_ask_thread ON items (thread_key)
  WHERE kind = 'task' AND instr(tags, '"ask"') > 0 AND status NOT IN ('done', 'canceled') AND thread_key IS NOT NULL;
CREATE INDEX items_thread_key ON items (thread_key) WHERE thread_key IS NOT NULL;
CREATE INDEX items_channel ON items (channel_id, created_at DESC) WHERE kind = 'message';
CREATE INDEX items_observed ON items (observed_at DESC);
CREATE INDEX items_url ON items (url) WHERE url IS NOT NULL;

CREATE TABLE activities (
  seq             INTEGER PRIMARY KEY,
  id              TEXT NOT NULL UNIQUE,
  source          TEXT NOT NULL,
  source_event_id TEXT NOT NULL,
  verb            TEXT NOT NULL,
  actor_id        TEXT,
  object_id       TEXT,
  target_id       TEXT,
  occurred_at     INTEGER NOT NULL,
  observed_at     INTEGER,
  payload         TEXT,
  UNIQUE (source, source_event_id)
) STRICT;
CREATE INDEX activities_occurred ON activities (occurred_at DESC);
CREATE INDEX activities_actor ON activities (actor_id, occurred_at DESC);
CREATE INDEX activities_target ON activities (target_id, seq) WHERE target_id IS NOT NULL;
CREATE INDEX activities_handoff ON activities (seq) WHERE verb = 'handoff';

CREATE TABLE links (
  src         TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  dst         TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  rel         TEXT NOT NULL,
  origin      TEXT NOT NULL,
  evidence    TEXT,
  observed_at INTEGER,
  created_at  INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  PRIMARY KEY (src, dst, rel)
) STRICT;
CREATE INDEX links_dst ON links (dst, rel);

CREATE TABLE link_history (
  seq        INTEGER PRIMARY KEY,
  src        TEXT NOT NULL,
  dst        TEXT NOT NULL,
  rel        TEXT NOT NULL,
  origin     TEXT,
  evidence   TEXT,
  valid_at   INTEGER,
  invalid_at INTEGER,
  reason     TEXT
) STRICT;

CREATE TABLE identities (
  id           INTEGER PRIMARY KEY,
  person_id    TEXT NOT NULL,
  source       TEXT NOT NULL,
  account      TEXT,
  account_id   TEXT NOT NULL,
  handle       TEXT,
  display_name TEXT,
  email        TEXT,
  origin       TEXT NOT NULL,
  confirmed    INTEGER NOT NULL DEFAULT 0,
  created_at   INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  UNIQUE (source, account_id)
) STRICT;
CREATE INDEX identities_person ON identities (person_id);

CREATE TABLE subscriptions (
  id         TEXT PRIMARY KEY,
  source     TEXT NOT NULL,
  account    TEXT NOT NULL,
  kind       TEXT NOT NULL,
  scope_id   TEXT NOT NULL,
  person_id  TEXT,
  enabled    INTEGER NOT NULL DEFAULT 1,
  seeded_at  INTEGER,
  created_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  note       TEXT
) STRICT;

CREATE TABLE sync_state (
  subscription_id TEXT PRIMARY KEY,
  cursor          TEXT,
  synced_at       INTEGER,
  last_status     TEXT,
  note            TEXT
) STRICT;

CREATE TABLE collect_runs (
  id              INTEGER PRIMARY KEY,
  subscription_id TEXT,
  status          TEXT,
  started_at      INTEGER,
  finished_at     INTEGER,
  counts          TEXT,
  error           TEXT
) STRICT;

CREATE TABLE watched_threads (
  channel_id   TEXT NOT NULL,
  thread_ts    TEXT NOT NULL,
  account      TEXT,
  person_id    TEXT,
  watch_until  INTEGER,
  last_checked INTEGER,
  PRIMARY KEY (channel_id, thread_ts)
) STRICT;

CREATE TABLE link_refs (
  message_id     TEXT NOT NULL,
  url            TEXT NOT NULL,
  target_item_id TEXT,
  status         TEXT,
  checked_at     INTEGER,
  PRIMARY KEY (message_id, url)
) STRICT;

CREATE TABLE topic_rules (
  id         INTEGER PRIMARY KEY,
  topic_id   TEXT NOT NULL,
  project_id TEXT NOT NULL,
  enabled    INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;

CREATE TABLE topic_overrides (
  item_id    TEXT NOT NULL,
  topic_id   TEXT NOT NULL,
  action     TEXT NOT NULL,
  reason     TEXT,
  decided_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  PRIMARY KEY (item_id, topic_id)
) STRICT;

CREATE TABLE enrich_runs (
  id          INTEGER PRIMARY KEY,
  stage       TEXT NOT NULL,
  started_at  INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  finished_at INTEGER,
  calls       INTEGER,
  cost_usd    REAL,
  status      TEXT,
  note        TEXT
) STRICT;

-- 활동 표는 덧붙이기만 하므로 맡기기 전달 기록을 따로 둔다.
CREATE TABLE handoff_push (
  activity_id TEXT PRIMARY KEY REFERENCES activities (id) ON DELETE CASCADE,
  outcome     TEXT NOT NULL,
  task_id     TEXT,
  error       TEXT,
  pushed_at   INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;

-- kg (memory 의 sync_state 와 겹쳐 kg_sync_state 로 바꿈)
CREATE TABLE kg_sync_state (
  only_row            INTEGER PRIMARY KEY DEFAULT 1 CHECK (only_row = 1),
  last_applied_commit TEXT NOT NULL,
  branch_commit       TEXT,
  applied_at          INTEGER NOT NULL
) STRICT;

CREATE TABLE validation_issues (
  id         INTEGER PRIMARY KEY,
  node_key   TEXT NOT NULL,
  rule       TEXT NOT NULL,
  severity   TEXT NOT NULL CHECK (severity IN ('error', 'warn')),
  message    TEXT NOT NULL,
  checked_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;

CREATE TABLE kg_meta (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,
  updated_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;
