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
