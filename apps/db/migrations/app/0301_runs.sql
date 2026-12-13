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
