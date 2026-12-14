-- 0.1.11 까지 나간 Postgres `app` DB 의 마이그레이션 (전환기 시험용 사본).
-- 0101_items.sql
-- app: 할 일 · 메모 · 처리 결정 · 합치기 (b01 §2). 할 일은 workspace 마다 있다.
CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE TABLE items (
  seq          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  id           text NOT NULL UNIQUE,
  kind         text NOT NULL,
  title        text,
  body         text,
  source       text NOT NULL,
  source_id    text NOT NULL,
  url          text,
  workspace    text NOT NULL,
  project      text,
  status       text,
  priority_level text CHECK (priority_level IS NULL OR priority_level IN ('urgent', 'high', 'medium', 'low', 'none')),
  priority     text,
  due          date,
  tier         text,
  tags         text[] NOT NULL DEFAULT '{}',
  meta         jsonb NOT NULL DEFAULT '{}',
  content_hash text,
  created_at   timestamptz,
  updated_at   timestamptz,
  done_at      timestamptz,
  observed_at  timestamptz,
  invalid_at   timestamptz,
  inserted_at  timestamptz NOT NULL DEFAULT now(),
  UNIQUE (source, source_id)
);
CREATE INDEX items_kind_status ON items (kind, status);
CREATE INDEX items_workspace ON items (workspace, kind, status);
CREATE INDEX items_title_trgm ON items USING gin (title gin_trgm_ops);
CREATE INDEX items_body_trgm  ON items USING gin (body  gin_trgm_ops);

CREATE TABLE item_decisions (
  item_id      text PRIMARY KEY REFERENCES items (id) ON DELETE CASCADE,
  action       text NOT NULL CHECK (action IN ('tomorrow', 'date', 'today', 'ignore', 'done')),
  until        date,
  basis_status text,
  reason       text,
  prev         jsonb,
  decided_at   timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE task_merges (
  merged_id  text PRIMARY KEY,
  keep_id    text NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  title      text,
  chat_turns integer NOT NULL DEFAULT 0,
  runs       integer NOT NULL DEFAULT 0,
  state      text NOT NULL DEFAULT 'summarizing' CHECK (state IN ('summarizing', 'done')),
  summary    text,
  summary_sent_at timestamptz,
  error      text,
  merged_at  timestamptz NOT NULL
);
CREATE INDEX task_merges_keep ON task_merges (keep_id);

-- 원문 있는 할 일을 합치거나 지웠을 때 재수집을 막는다.
CREATE TABLE task_tombstones (
  source     text NOT NULL,
  source_id  text NOT NULL,
  reason     text NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (source, source_id)
);

-- 할 일 ↔ 원문·티켓·지식 연결 (rel: source · ticket · knowledge · sent · ref).
CREATE TABLE external_ref (
  item_id    text NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  rel        text NOT NULL,
  ref        text NOT NULL,
  url        text,
  title      text,
  created_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (item_id, rel, ref)
);
CREATE INDEX external_ref_ref ON external_ref (ref);

-- 0201_chat.sql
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

-- 0301_runs.sql
-- runs: 맡긴 일 · 반복 예약 · 맡기기 · 트리거 · 시안 코멘트 (b01 §2).
CREATE TABLE run_schedules (
  id           text PRIMARY KEY,
  title        text NOT NULL,
  note         text,
  weekdays     integer[] NOT NULL,
  at_minute    integer NOT NULL CHECK (at_minute BETWEEN 0 AND 1439),
  enabled      boolean NOT NULL DEFAULT true,
  task_id      text REFERENCES items (id) ON DELETE SET NULL,
  role         text,
  model        text,
  last_fired   date,
  last_skipped date,
  recur        jsonb,
  last_at      timestamptz,
  created_at   timestamptz NOT NULL
);

CREATE TABLE runs (
  id               text PRIMARY KEY,
  task_id          text NOT NULL REFERENCES items (id),
  session_id       text REFERENCES chat_sessions (id),
  state            text NOT NULL CHECK (state IN ('queued', 'planning', 'working', 'waiting', 'done', 'failed', 'stopped')),
  origin           text NOT NULL DEFAULT 'app',
  start_after      timestamptz,
  schedule_id      text REFERENCES run_schedules (id) ON DELETE SET NULL,
  waiting_for      text,
  plan_approved_at timestamptz,
  prev_status      text,
  note             text,
  model            text,
  role             text,
  kind             text CHECK (kind IS NULL OR kind IN ('doc', 'code', 'reply', 'other')),
  estimate_minutes integer,
  plan             text,
  project          text,
  branch           text,
  worktree         text,
  ticket_ref       text,
  ticket_url       text,
  pr_url           text,
  draft_title      text,
  draft_body       text,
  preview          text,
  summary          text,
  questions        jsonb NOT NULL DEFAULT '[]',
  nudges           integer NOT NULL DEFAULT 0,
  resumes          integer NOT NULL DEFAULT 0,
  pending_result   boolean NOT NULL DEFAULT false,
  merged_from      text,
  last_error       text,
  started_at       timestamptz NOT NULL,
  updated_at       timestamptz NOT NULL,
  finished_at      timestamptz,
  seen_at          timestamptz
);
CREATE INDEX runs_session   ON runs (session_id);
CREATE INDEX runs_live_task ON runs (task_id) WHERE state IN ('queued', 'planning', 'working', 'waiting');
CREATE INDEX runs_queued    ON runs (started_at) WHERE state = 'queued';

CREATE TABLE slack_handoffs (
  key        text PRIMARY KEY,
  task_id    text REFERENCES items (id),
  run_id     text,
  outcome    text NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE run_triggers (
  task_id    text PRIMARY KEY REFERENCES items (id),
  kind       text NOT NULL,
  outcome    text NOT NULL,
  reason     text,
  run_id     text,
  source_ref text,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE trigger_cursors (
  feed       text PRIMARY KEY,
  cursor     text NOT NULL,
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE preview_comments (
  id         text PRIMARY KEY,
  task_id    text NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  n          integer NOT NULL,
  run_id     text NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
  anchor     text,
  quote      text,
  body       text NOT NULL,
  sent_at    timestamptz,
  sent_to    text,
  created_at timestamptz NOT NULL,
  UNIQUE (task_id, n)
);
CREATE INDEX preview_comments_run ON preview_comments (run_id);

-- 0302_batch_jobs.sql
-- runs: 예약 프롬프트 작업 (b01 §3-6).
CREATE TABLE batch_jobs (
  id         text PRIMARY KEY,
  title      text NOT NULL,
  prompt     text NOT NULL,
  recur      jsonb NOT NULL,
  model      text,
  effort     text,
  tools      text NOT NULL DEFAULT 'read' CHECK (tools IN ('none', 'read')),
  notify     boolean NOT NULL DEFAULT true,
  enabled    boolean NOT NULL DEFAULT true,
  last_at    timestamptz,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE batch_job_runs (
  id          text PRIMARY KEY,
  job_id      text NOT NULL REFERENCES batch_jobs (id) ON DELETE CASCADE,
  state       text NOT NULL CHECK (state IN ('running', 'done', 'failed', 'skipped')),
  origin      text NOT NULL DEFAULT 'schedule' CHECK (origin IN ('schedule', 'manual')),
  output      text,
  error       text,
  cost_usd    double precision,
  started_at  timestamptz NOT NULL DEFAULT now(),
  finished_at timestamptz
);
CREATE INDEX batch_job_runs_job ON batch_job_runs (job_id, started_at DESC);

-- 0401_knowledge.sql
-- b04 §4-2 후보 기억 · 진위 판정 · 충돌 점검 · 검색 로그.
CREATE TABLE knowledge_candidates (
  id          text PRIMARY KEY,
  vault       text NOT NULL,
  bundle      text NOT NULL DEFAULT 'knowledge' CHECK (bundle IN ('knowledge', 'user')),
  type        text NOT NULL,
  title       text NOT NULL,
  body        text NOT NULL DEFAULT '',
  topic       text,
  person      text,
  fact_key    text,
  value       text,
  qualifiers  jsonb NOT NULL DEFAULT '{}',
  phenomenon_at timestamptz,
  sources     jsonb NOT NULL DEFAULT '[]',
  tier        text NOT NULL DEFAULT 'short' CHECK (tier IN ('short', 'long', 'pinned')),
  status      text NOT NULL DEFAULT 'candidate' CHECK (status IN ('candidate', 'confirmed', 'disputed', 'deprecated', 'rejected')),
  links       integer NOT NULL DEFAULT 0,
  content_hash text NOT NULL,
  origin      text NOT NULL,          -- remember · run · output · enrich
  origin_ref  text,
  expires_at  timestamptz,
  file_path   text,                   -- 확정 후 OKF 파일 경로
  created_at  timestamptz NOT NULL DEFAULT now(),
  decided_at  timestamptz,
  decided_by  text                    -- 'human' · 'auto' · 'judge'
);
CREATE INDEX knowledge_candidates_status ON knowledge_candidates (status, tier);
CREATE INDEX knowledge_candidates_hash ON knowledge_candidates (content_hash);
CREATE INDEX knowledge_candidates_fact ON knowledge_candidates (fact_key) WHERE fact_key IS NOT NULL;

-- 진위 상태 정본: 마지막 행 (append-only).
CREATE TABLE truth_judgments (
  id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  subject    text NOT NULL,           -- 노드 키 · urn_id · 후보 id
  verdict    text NOT NULL CHECK (verdict IN ('confirmed', 'candidate', 'disputed', 'deprecated', 'superseded', 'scoped_coexist', 'rejected')),
  decided_by text NOT NULL,
  reason     text,
  other      text,
  at         timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX truth_judgments_subject ON truth_judgments (subject, id DESC);

CREATE TABLE knowledge_checks (
  id          text PRIMARY KEY,
  a           text NOT NULL,
  b           text NOT NULL,
  verdict     text NOT NULL CHECK (verdict IN ('contradict', 'supersede', 'scoped_coexist', 'unrelated', 'pending')),
  stage       integer NOT NULL CHECK (stage IN (1, 2, 3)),
  state       text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'resolved')),
  reason      text,
  resolution  text,
  created_at  timestamptz NOT NULL DEFAULT now(),
  resolved_at timestamptz,
  UNIQUE (a, b)
);

CREATE TABLE search_log (
  id      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  surface text NOT NULL,              -- cmdk · mcp · eval
  query   text NOT NULL,
  hits    integer NOT NULL,
  top     jsonb NOT NULL DEFAULT '[]',
  at      timestamptz NOT NULL DEFAULT now()
);

-- knowledge: 후보 기억 보조 열 · 충돌 판정 확신도.
ALTER TABLE knowledge_candidates ADD COLUMN IF NOT EXISTS quote text;
ALTER TABLE knowledge_candidates ADD COLUMN IF NOT EXISTS urn_id text;
ALTER TABLE knowledge_candidates ADD COLUMN IF NOT EXISTS relations jsonb NOT NULL DEFAULT '[]';
-- 확정 시 대체할 기존 노드 키 (1단 자동 supersede)
ALTER TABLE knowledge_candidates ADD COLUMN IF NOT EXISTS supersedes text;
CREATE INDEX IF NOT EXISTS knowledge_candidates_origin ON knowledge_candidates (origin, origin_ref);
ALTER TABLE knowledge_checks ADD COLUMN IF NOT EXISTS confidence real;

-- 0501_outputs.sql
-- b06 §4 외부 쓰기 단일 관문.
CREATE TABLE outputs (
  id              text PRIMARY KEY,
  target          text NOT NULL CHECK (target IN ('linear', 'slack')),
  kind            text NOT NULL,        -- linear_create · linear_comment · linear_state · slack_dm
  task_id         text REFERENCES items (id) ON DELETE SET NULL,
  run_id          text,
  account         text,
  payload         jsonb NOT NULL,
  state           text NOT NULL DEFAULT 'queued' CHECK (state IN ('held', 'queued', 'sending', 'sent', 'failed', 'canceled')),
  idempotency_key text NOT NULL UNIQUE,
  attempts        integer NOT NULL DEFAULT 0,
  last_error      text,
  result          jsonb,
  created_at      timestamptz NOT NULL DEFAULT now(),
  sent_at         timestamptz,
  facts_at        timestamptz          -- 출력 사실 추출을 마친 시각
);
CREATE INDEX outputs_queued ON outputs (created_at) WHERE state = 'queued';

-- 0502_watches.sql
-- b06 §5 Trigger · Watch.
CREATE TABLE watches (
  id           text PRIMARY KEY,
  task_id      text NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  schedule     text NOT NULL DEFAULT 'hourly',   -- 'hourly' · 'daily@HH:MM' · 'every:<minutes>'
  state        text NOT NULL DEFAULT 'wait' CHECK (state IN ('wait', 'pause', 'done', 'delete')),
  auto         boolean NOT NULL DEFAULT false,
  next_due     timestamptz,
  last_checked timestamptz,
  last_skipped timestamptz,
  last_changed timestamptz,
  last_error   text,
  created_at   timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX watches_task ON watches (task_id);

CREATE TABLE watch_refs (
  watch_id  text NOT NULL REFERENCES watches (id) ON DELETE CASCADE,
  url       text NOT NULL,
  kind      text NOT NULL CHECK (kind IN ('slack', 'notion', 'linear', 'github', 'web')),
  checksum  text,
  content   text,
  failures  integer NOT NULL DEFAULT 0,
  enabled   boolean NOT NULL DEFAULT true,
  PRIMARY KEY (watch_id, url)
);

CREATE TABLE watch_links (
  watch_id   text NOT NULL REFERENCES watches (id) ON DELETE CASCADE,
  url        text NOT NULL,
  first_seen timestamptz NOT NULL DEFAULT now(),
  read_at    timestamptz,
  summary    text,
  error      text,
  PRIMARY KEY (watch_id, url)
);

CREATE TABLE watch_checks (
  id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  watch_id   text NOT NULL REFERENCES watches (id) ON DELETE CASCADE,
  checked_at timestamptz NOT NULL DEFAULT now(),
  changed    boolean NOT NULL,
  model_used boolean NOT NULL DEFAULT false,
  note       text
);

-- 0503_plugin_registry_cache.sql
-- 04 §4-3: 검증한 레지스트리 원문 · 서명. 읽을 때마다 다시 검증하고, serial 은 역행 거절 기준이다.
CREATE TABLE plugin_registry_cache (
  repo       text PRIMARY KEY,
  serial     bigint NOT NULL,
  body       text NOT NULL,
  signature  text NOT NULL,
  fetched_at timestamptz NOT NULL DEFAULT now()
);

-- 0601_market.sql
-- market (03 §4). id 는 다른 표처럼 ULID 글자, tting 쪽 id 는 받은 글자 그대로.
CREATE TABLE market_cache (
  key         text PRIMARY KEY,
  body        jsonb NOT NULL,
  lang        text NOT NULL,
  fetched_at  timestamptz NOT NULL,
  expires_at  timestamptz NOT NULL
);

CREATE TABLE market_runs (
  id                 text PRIMARY KEY,
  sku_id             text NOT NULL,
  name               text NOT NULL,
  tting_run_id       text NOT NULL UNIQUE,
  tting_workflow_id  text NOT NULL,
  kind               text NOT NULL CHECK (kind IN ('once', 'direct', 'subscription')),
  state              text NOT NULL CHECK (state IN ('queued', 'running', 'succeeded', 'failed', 'canceled')),
  points             bigint,
  error              text,
  artifact_refs      jsonb NOT NULL DEFAULT '[]',
  started_at         timestamptz,
  finished_at        timestamptz,
  created_at         timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX market_runs_live ON market_runs (created_at) WHERE state IN ('queued', 'running');

-- 0701_oauth_clients.sql
-- accounts (05 §1): OAuth 클라이언트 캐시. 공개 클라이언트 ID 만 두고, 시크릿 · 토큰 열은 두지 않는다.
CREATE TABLE oauth_clients (
  id           text PRIMARY KEY,
  provider     text NOT NULL,
  method       text NOT NULL CHECK (method IN ('dcr', 'my_app')),
  issuer       text NOT NULL DEFAULT '',
  redirect_uri text NOT NULL DEFAULT '',
  client_id    text NOT NULL,
  created_at   timestamptz NOT NULL DEFAULT now(),
  UNIQUE (method, provider, issuer, redirect_uri)
);
CREATE INDEX oauth_clients_issuer ON oauth_clients (issuer, redirect_uri) WHERE method = 'dcr';

-- 0711_run_schedules_recur_only.sql
-- 반복 예약 주기는 recur 하나. 옛 weekly 칸을 recur 로 옮기고 지운다.
UPDATE run_schedules
   SET recur = jsonb_build_object('kind', 'weekly', 'weekdays', to_jsonb(weekdays), 'at_minute', at_minute)
 WHERE recur IS NULL;
UPDATE run_schedules
   SET last_at = GREATEST(
         last_at,
         (last_fired + at_minute * interval '1 minute') AT TIME ZONE 'UTC',
         (last_skipped + at_minute * interval '1 minute') AT TIME ZONE 'UTC')
 WHERE last_fired IS NOT NULL OR last_skipped IS NOT NULL;
ALTER TABLE run_schedules
  ALTER COLUMN recur SET NOT NULL,
  DROP COLUMN weekdays,
  DROP COLUMN at_minute,
  DROP COLUMN last_skipped;

