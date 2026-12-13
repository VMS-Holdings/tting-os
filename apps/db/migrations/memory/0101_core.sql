-- b06 §1-1 memory DB 핵심 DDL.
CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE TABLE items (
  seq          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  id           text NOT NULL UNIQUE,
  kind         text NOT NULL,
  title        text,
  body         text,
  source       text NOT NULL,
  source_id    text NOT NULL,
  account      text,
  url          text,
  status       text,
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
CREATE INDEX items_kind ON items (kind, source);
CREATE INDEX items_title_trgm ON items USING gin (title gin_trgm_ops);
CREATE INDEX items_body_trgm  ON items USING gin (body  gin_trgm_ops);
CREATE UNIQUE INDEX items_open_ask_thread ON items ((meta->>'thread_key'))
  WHERE kind = 'task' AND tags @> ARRAY['ask'] AND status NOT IN ('done', 'canceled') AND meta ? 'thread_key';

CREATE TABLE activities (
  seq             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  id              text NOT NULL UNIQUE,
  source          text NOT NULL,
  source_event_id text NOT NULL,
  verb            text NOT NULL,
  actor_id        text,
  object_id       text,
  target_id       text,
  occurred_at     timestamptz NOT NULL,
  observed_at     timestamptz,
  payload         jsonb,
  UNIQUE (source, source_event_id)
);
CREATE INDEX activities_occurred ON activities (occurred_at DESC);

CREATE TABLE links (
  src text NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  dst text NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  rel text NOT NULL, origin text NOT NULL, evidence text, observed_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (src, dst, rel)
);
CREATE INDEX links_dst ON links (dst, rel);
CREATE TABLE link_history (
  seq bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  src text NOT NULL, dst text NOT NULL, rel text NOT NULL,
  origin text, evidence text, valid_at timestamptz, invalid_at timestamptz, reason text
);
CREATE TABLE identities (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  person_id text NOT NULL, source text NOT NULL, account text, account_id text NOT NULL,
  handle text, display_name text, email text, origin text NOT NULL, confirmed boolean NOT NULL DEFAULT false,
  created_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (source, account_id)
);
CREATE TABLE subscriptions (
  id text PRIMARY KEY, source text NOT NULL, account text NOT NULL,
  kind text NOT NULL, scope_id text NOT NULL, person_id text,
  enabled boolean NOT NULL DEFAULT true, seeded_at timestamptz, created_at timestamptz NOT NULL DEFAULT now(), note text
);
CREATE TABLE sync_state ( subscription_id text PRIMARY KEY, cursor text, synced_at timestamptz, last_status text, note text );
CREATE TABLE collect_runs ( id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, subscription_id text, status text, started_at timestamptz, finished_at timestamptz, counts jsonb, error text );
CREATE TABLE watched_threads ( channel_id text NOT NULL, thread_ts text NOT NULL, account text, person_id text, watch_until timestamptz, last_checked timestamptz, PRIMARY KEY (channel_id, thread_ts) );
CREATE TABLE link_refs ( message_id text NOT NULL, url text NOT NULL, target_item_id text, status text, checked_at timestamptz, PRIMARY KEY (message_id, url) );
CREATE TABLE topic_rules ( id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, topic_id text NOT NULL, project_id text NOT NULL, enabled boolean NOT NULL DEFAULT true, created_at timestamptz NOT NULL DEFAULT now() );
CREATE TABLE topic_overrides ( item_id text NOT NULL, topic_id text NOT NULL, action text NOT NULL, reason text, decided_at timestamptz NOT NULL DEFAULT now(), PRIMARY KEY (item_id, topic_id) );
CREATE TABLE enrich_runs ( id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, stage text NOT NULL, started_at timestamptz NOT NULL DEFAULT now(), finished_at timestamptz, calls integer, cost_usd numeric(10,4), status text, note text );
