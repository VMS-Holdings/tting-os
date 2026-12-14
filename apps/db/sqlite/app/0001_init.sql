-- 출처: Postgres `app` DB (migrations/app 0101~0711 의 마지막 모양).

CREATE TABLE outbox (
  seq        INTEGER PRIMARY KEY AUTOINCREMENT,
  table_name TEXT NOT NULL,
  row_key    TEXT NOT NULL,
  op         TEXT NOT NULL CHECK (op IN ('upsert', 'delete')),
  at         INTEGER NOT NULL
) STRICT;

-- app
CREATE TABLE items (
  seq            INTEGER PRIMARY KEY,
  id             TEXT NOT NULL UNIQUE,
  kind           TEXT NOT NULL,
  title          TEXT,
  body           TEXT,
  source         TEXT NOT NULL,
  source_id      TEXT NOT NULL,
  url            TEXT,
  workspace      TEXT NOT NULL,
  project        TEXT,
  status         TEXT,
  priority_level TEXT CHECK (priority_level IS NULL OR priority_level IN ('urgent', 'high', 'medium', 'low', 'none')),
  priority       TEXT,
  due            TEXT,
  tier           TEXT,
  tags           TEXT NOT NULL DEFAULT '[]',
  meta           TEXT NOT NULL DEFAULT '{}',
  content_hash   TEXT,
  created_at     INTEGER,
  updated_at     INTEGER,
  done_at        INTEGER,
  observed_at    INTEGER,
  invalid_at     INTEGER,
  inserted_at    INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  UNIQUE (source, source_id)
) STRICT;
CREATE INDEX items_kind_status ON items (kind, status);
CREATE INDEX items_workspace ON items (workspace, kind, status);

CREATE TABLE item_decisions (
  item_id      TEXT PRIMARY KEY REFERENCES items (id) ON DELETE CASCADE,
  action       TEXT NOT NULL CHECK (action IN ('tomorrow', 'date', 'today', 'ignore', 'done')),
  until        TEXT,
  basis_status TEXT,
  reason       TEXT,
  prev         TEXT,
  decided_at   INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;

CREATE TABLE task_merges (
  merged_id       TEXT PRIMARY KEY,
  keep_id         TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  title           TEXT,
  chat_turns      INTEGER NOT NULL DEFAULT 0,
  runs            INTEGER NOT NULL DEFAULT 0,
  state           TEXT NOT NULL DEFAULT 'summarizing' CHECK (state IN ('summarizing', 'done')),
  summary         TEXT,
  summary_sent_at INTEGER,
  error           TEXT,
  merged_at       INTEGER NOT NULL
) STRICT;
CREATE INDEX task_merges_keep ON task_merges (keep_id);

CREATE TABLE task_tombstones (
  source     TEXT NOT NULL,
  source_id  TEXT NOT NULL,
  reason     TEXT NOT NULL,
  created_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  PRIMARY KEY (source, source_id)
) STRICT;

CREATE TABLE external_ref (
  item_id    TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  rel        TEXT NOT NULL,
  ref        TEXT NOT NULL,
  url        TEXT,
  title      TEXT,
  created_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  PRIMARY KEY (item_id, rel, ref)
) STRICT;
CREATE INDEX external_ref_ref ON external_ref (ref);

-- chat
CREATE TABLE chat_sessions (
  id                TEXT PRIMARY KEY,
  kind              TEXT NOT NULL CHECK (kind IN ('app', 'terminal', 'run')),
  claude_session_id TEXT NOT NULL UNIQUE,
  task_id           TEXT REFERENCES items (id) ON DELETE SET NULL,
  date              TEXT NOT NULL,
  title             TEXT,
  cwd               TEXT,
  project           TEXT,
  model             TEXT,
  transcript_path   TEXT,
  started_at        INTEGER NOT NULL,
  last_at           INTEGER NOT NULL,
  turns             INTEGER NOT NULL DEFAULT 0,
  cost_usd          REAL NOT NULL DEFAULT 0,
  promises_at       INTEGER,
  done_at           INTEGER,
  deleted_at        INTEGER,
  engine_started    INTEGER NOT NULL DEFAULT 0,
  carry_over        INTEGER NOT NULL DEFAULT 0,
  merged_sent       TEXT NOT NULL DEFAULT '[]'
) STRICT;
CREATE INDEX chat_sessions_date ON chat_sessions (date DESC, last_at DESC);
CREATE INDEX chat_sessions_task ON chat_sessions (task_id) WHERE task_id IS NOT NULL;

CREATE TABLE chat_messages (
  session_id TEXT NOT NULL REFERENCES chat_sessions (id) ON DELETE CASCADE,
  seq        INTEGER NOT NULL,
  role       TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'tool', 'system')),
  text       TEXT,
  meta       TEXT NOT NULL DEFAULT '{}',
  at         INTEGER NOT NULL,
  PRIMARY KEY (session_id, seq)
) STRICT;

-- runs
CREATE TABLE run_schedules (
  id         TEXT PRIMARY KEY,
  title      TEXT NOT NULL,
  note       TEXT,
  enabled    INTEGER NOT NULL DEFAULT 1,
  task_id    TEXT REFERENCES items (id) ON DELETE SET NULL,
  role       TEXT,
  model      TEXT,
  last_fired TEXT,
  recur      TEXT NOT NULL,
  last_at    INTEGER,
  created_at INTEGER NOT NULL
) STRICT;

CREATE TABLE runs (
  id               TEXT PRIMARY KEY,
  task_id          TEXT NOT NULL REFERENCES items (id),
  session_id       TEXT REFERENCES chat_sessions (id),
  state            TEXT NOT NULL CHECK (state IN ('queued', 'planning', 'working', 'waiting', 'done', 'failed', 'stopped')),
  origin           TEXT NOT NULL DEFAULT 'app',
  start_after      INTEGER,
  schedule_id      TEXT REFERENCES run_schedules (id) ON DELETE SET NULL,
  waiting_for      TEXT,
  plan_approved_at INTEGER,
  prev_status      TEXT,
  note             TEXT,
  model            TEXT,
  role             TEXT,
  kind             TEXT CHECK (kind IS NULL OR kind IN ('doc', 'code', 'reply', 'other')),
  estimate_minutes INTEGER,
  plan             TEXT,
  project          TEXT,
  branch           TEXT,
  worktree         TEXT,
  ticket_ref       TEXT,
  ticket_url       TEXT,
  pr_url           TEXT,
  draft_title      TEXT,
  draft_body       TEXT,
  preview          TEXT,
  summary          TEXT,
  questions        TEXT NOT NULL DEFAULT '[]',
  nudges           INTEGER NOT NULL DEFAULT 0,
  resumes          INTEGER NOT NULL DEFAULT 0,
  pending_result   INTEGER NOT NULL DEFAULT 0,
  merged_from      TEXT,
  last_error       TEXT,
  started_at       INTEGER NOT NULL,
  updated_at       INTEGER NOT NULL,
  finished_at      INTEGER,
  seen_at          INTEGER
) STRICT;
CREATE INDEX runs_session   ON runs (session_id);
CREATE INDEX runs_live_task ON runs (task_id) WHERE state IN ('queued', 'planning', 'working', 'waiting');
CREATE INDEX runs_queued    ON runs (started_at) WHERE state = 'queued';

CREATE TABLE slack_handoffs (
  key        TEXT PRIMARY KEY,
  task_id    TEXT REFERENCES items (id),
  run_id     TEXT,
  outcome    TEXT NOT NULL,
  created_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;

CREATE TABLE run_triggers (
  task_id    TEXT PRIMARY KEY REFERENCES items (id),
  kind       TEXT NOT NULL,
  outcome    TEXT NOT NULL,
  reason     TEXT,
  run_id     TEXT,
  source_ref TEXT,
  created_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;

CREATE TABLE trigger_cursors (
  feed       TEXT PRIMARY KEY,
  cursor     TEXT NOT NULL,
  updated_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;

CREATE TABLE preview_comments (
  id         TEXT PRIMARY KEY,
  task_id    TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  n          INTEGER NOT NULL,
  run_id     TEXT NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
  anchor     TEXT,
  quote      TEXT,
  body       TEXT NOT NULL,
  sent_at    INTEGER,
  sent_to    TEXT,
  created_at INTEGER NOT NULL,
  UNIQUE (task_id, n)
) STRICT;
CREATE INDEX preview_comments_run ON preview_comments (run_id);

CREATE TABLE batch_jobs (
  id         TEXT PRIMARY KEY,
  title      TEXT NOT NULL,
  prompt     TEXT NOT NULL,
  recur      TEXT NOT NULL,
  model      TEXT,
  effort     TEXT,
  tools      TEXT NOT NULL DEFAULT 'read' CHECK (tools IN ('none', 'read')),
  notify     INTEGER NOT NULL DEFAULT 1,
  enabled    INTEGER NOT NULL DEFAULT 1,
  last_at    INTEGER,
  created_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;

CREATE TABLE batch_job_runs (
  id          TEXT PRIMARY KEY,
  job_id      TEXT NOT NULL REFERENCES batch_jobs (id) ON DELETE CASCADE,
  state       TEXT NOT NULL CHECK (state IN ('running', 'done', 'failed', 'skipped')),
  origin      TEXT NOT NULL DEFAULT 'schedule' CHECK (origin IN ('schedule', 'manual')),
  output      TEXT,
  error       TEXT,
  cost_usd    REAL,
  started_at  INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  finished_at INTEGER
) STRICT;
CREATE INDEX batch_job_runs_job ON batch_job_runs (job_id, started_at DESC);

-- knowledge
CREATE TABLE knowledge_candidates (
  id            TEXT PRIMARY KEY,
  vault         TEXT NOT NULL,
  bundle        TEXT NOT NULL DEFAULT 'knowledge' CHECK (bundle IN ('knowledge', 'user')),
  type          TEXT NOT NULL,
  title         TEXT NOT NULL,
  body          TEXT NOT NULL DEFAULT '',
  topic         TEXT,
  person        TEXT,
  fact_key      TEXT,
  value         TEXT,
  qualifiers    TEXT NOT NULL DEFAULT '{}',
  phenomenon_at INTEGER,
  sources       TEXT NOT NULL DEFAULT '[]',
  tier          TEXT NOT NULL DEFAULT 'short' CHECK (tier IN ('short', 'long', 'pinned')),
  status        TEXT NOT NULL DEFAULT 'candidate' CHECK (status IN ('candidate', 'confirmed', 'disputed', 'deprecated', 'rejected')),
  links         INTEGER NOT NULL DEFAULT 0,
  content_hash  TEXT NOT NULL,
  origin        TEXT NOT NULL,
  origin_ref    TEXT,
  expires_at    INTEGER,
  file_path     TEXT,
  created_at    INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  decided_at    INTEGER,
  decided_by    TEXT,
  quote         TEXT,
  urn_id        TEXT,
  relations     TEXT NOT NULL DEFAULT '[]',
  supersedes    TEXT
) STRICT;
CREATE INDEX knowledge_candidates_status ON knowledge_candidates (status, tier);
CREATE INDEX knowledge_candidates_hash ON knowledge_candidates (content_hash);
CREATE INDEX knowledge_candidates_fact ON knowledge_candidates (fact_key) WHERE fact_key IS NOT NULL;
CREATE INDEX knowledge_candidates_origin ON knowledge_candidates (origin, origin_ref);

-- 진위 상태 정본은 subject 의 마지막 행이다 (덧붙이기만 한다).
CREATE TABLE truth_judgments (
  id         INTEGER PRIMARY KEY,
  subject    TEXT NOT NULL,
  verdict    TEXT NOT NULL CHECK (verdict IN ('confirmed', 'candidate', 'disputed', 'deprecated', 'superseded', 'scoped_coexist', 'rejected')),
  decided_by TEXT NOT NULL,
  reason     TEXT,
  other      TEXT,
  at         INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;
CREATE INDEX truth_judgments_subject ON truth_judgments (subject, id DESC);

CREATE TABLE knowledge_checks (
  id          TEXT PRIMARY KEY,
  a           TEXT NOT NULL,
  b           TEXT NOT NULL,
  verdict     TEXT NOT NULL CHECK (verdict IN ('contradict', 'supersede', 'scoped_coexist', 'unrelated', 'pending')),
  stage       INTEGER NOT NULL CHECK (stage IN (1, 2, 3)),
  state       TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'resolved')),
  reason      TEXT,
  resolution  TEXT,
  created_at  INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  resolved_at INTEGER,
  confidence  REAL,
  UNIQUE (a, b)
) STRICT;

CREATE TABLE search_log (
  id      INTEGER PRIMARY KEY,
  surface TEXT NOT NULL,
  query   TEXT NOT NULL,
  hits    INTEGER NOT NULL,
  top     TEXT NOT NULL DEFAULT '[]',
  at      INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;

-- outputs · watch · plugins
CREATE TABLE outputs (
  id              TEXT PRIMARY KEY,
  target          TEXT NOT NULL CHECK (target IN ('linear', 'slack')),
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
CREATE INDEX outputs_queued ON outputs (created_at) WHERE state = 'queued';

CREATE TABLE watches (
  id           TEXT PRIMARY KEY,
  task_id      TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  schedule     TEXT NOT NULL DEFAULT 'hourly',
  state        TEXT NOT NULL DEFAULT 'wait' CHECK (state IN ('wait', 'pause', 'done', 'delete')),
  auto         INTEGER NOT NULL DEFAULT 0,
  next_due     INTEGER,
  last_checked INTEGER,
  last_skipped INTEGER,
  last_changed INTEGER,
  last_error   TEXT,
  created_at   INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;
CREATE UNIQUE INDEX watches_task ON watches (task_id);

CREATE TABLE watch_refs (
  watch_id TEXT NOT NULL REFERENCES watches (id) ON DELETE CASCADE,
  url      TEXT NOT NULL,
  kind     TEXT NOT NULL CHECK (kind IN ('slack', 'notion', 'linear', 'github', 'web')),
  checksum TEXT,
  content  TEXT,
  failures INTEGER NOT NULL DEFAULT 0,
  enabled  INTEGER NOT NULL DEFAULT 1,
  PRIMARY KEY (watch_id, url)
) STRICT;

CREATE TABLE watch_links (
  watch_id   TEXT NOT NULL REFERENCES watches (id) ON DELETE CASCADE,
  url        TEXT NOT NULL,
  first_seen INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  read_at    INTEGER,
  summary    TEXT,
  error      TEXT,
  PRIMARY KEY (watch_id, url)
) STRICT;

CREATE TABLE watch_checks (
  id         INTEGER PRIMARY KEY,
  watch_id   TEXT NOT NULL REFERENCES watches (id) ON DELETE CASCADE,
  checked_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  changed    INTEGER NOT NULL,
  model_used INTEGER NOT NULL DEFAULT 0,
  note       TEXT
) STRICT;

-- serial 은 레지스트리 역행을 거절하는 기준이다.
CREATE TABLE plugin_registry_cache (
  repo       TEXT PRIMARY KEY,
  serial     INTEGER NOT NULL,
  body       TEXT NOT NULL,
  signature  TEXT NOT NULL,
  fetched_at INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;

-- market · accounts
CREATE TABLE market_cache (
  key        TEXT PRIMARY KEY,
  body       TEXT NOT NULL,
  lang       TEXT NOT NULL,
  fetched_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL
) STRICT;

CREATE TABLE market_runs (
  id                TEXT PRIMARY KEY,
  sku_id            TEXT NOT NULL,
  name              TEXT NOT NULL,
  tting_run_id      TEXT NOT NULL UNIQUE,
  tting_workflow_id TEXT NOT NULL,
  kind              TEXT NOT NULL CHECK (kind IN ('once', 'direct', 'subscription')),
  state             TEXT NOT NULL CHECK (state IN ('queued', 'running', 'succeeded', 'failed', 'canceled')),
  points            INTEGER,
  error             TEXT,
  artifact_refs     TEXT NOT NULL DEFAULT '[]',
  started_at        INTEGER,
  finished_at       INTEGER,
  created_at        INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER))
) STRICT;
CREATE INDEX market_runs_live ON market_runs (created_at) WHERE state IN ('queued', 'running');

-- 공개 클라이언트 ID 만 둔다. 시크릿 · 토큰 열은 두지 않는다.
CREATE TABLE oauth_clients (
  id           TEXT PRIMARY KEY,
  provider     TEXT NOT NULL,
  method       TEXT NOT NULL CHECK (method IN ('dcr', 'my_app')),
  issuer       TEXT NOT NULL DEFAULT '',
  redirect_uri TEXT NOT NULL DEFAULT '',
  client_id    TEXT NOT NULL,
  created_at   INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  UNIQUE (method, provider, issuer, redirect_uri)
) STRICT;
CREATE INDEX oauth_clients_issuer ON oauth_clients (issuer, redirect_uri) WHERE method = 'dcr';
