-- market (03 §4). id 는 다른 표처럼 ULID 글자, tting 쪽 id 는 받은 글자 그대로.
CREATE TABLE market_cache (
  key         text PRIMARY KEY,
  body        jsonb NOT NULL,
  lang        text NOT NULL,
  fetched_at  timestamptz NOT NULL,
  expires_at  timestamptz NOT NULL
);

CREATE TABLE market_installs (
  id                text PRIMARY KEY,
  sku_id            text NOT NULL,
  sku_kind          text NOT NULL CHECK (sku_kind IN ('AGENT', 'SKILL', 'WORKFLOW', 'BUNDLE')),
  revision          integer NOT NULL,
  name              text NOT NULL,
  mode              text NOT NULL CHECK (mode IN ('local', 'fork')),
  state             text NOT NULL CHECK (state IN ('pending', 'installed', 'failed', 'removed')),
  error_key         text,
  latest_revision   integer,
  tting_install_id  text,
  installed_at      timestamptz,
  created_at        timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX market_installs_sku ON market_installs (sku_id) WHERE state = 'installed';

CREATE TABLE market_install_resources (
  id               text PRIMARY KEY,
  install_id       text NOT NULL REFERENCES market_installs (id) ON DELETE CASCADE,
  requirement_key  text,
  resource_kind    text NOT NULL CHECK (resource_kind IN ('AGENT', 'SKILL', 'WORKFLOW', 'MCP_SERVER', 'KNOWLEDGE', 'FILE', 'PLUGIN')),
  name             text,
  local_ref        text,
  origin           text NOT NULL CHECK (origin IN ('PRIMARY', 'BUNDLED', 'PICKED', 'CREATED', 'UNRESOLVED'))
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
