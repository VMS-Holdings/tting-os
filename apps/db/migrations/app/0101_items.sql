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
