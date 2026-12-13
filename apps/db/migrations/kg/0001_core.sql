-- b03 §4-1 kg DB 최종 DDL (0001~0005 합본).
CREATE EXTENSION IF NOT EXISTS pg_trgm;
CREATE EXTENSION IF NOT EXISTS vector;

CREATE TABLE bundles (
  name text PRIMARY KEY,
  root text NOT NULL UNIQUE
);

CREATE TABLE nodes (
  key             text PRIMARY KEY,
  bundle          text REFERENCES bundles (name),
  kind            text NOT NULL CHECK (kind IN ('concept', 'index', 'log', 'placeholder', 'url', 'tag')),
  doc_id          text,
  urn_id          text,
  type            text,
  title           text,
  status          text,
  rank            text NOT NULL DEFAULT 'preferred' CHECK (rank IN ('preferred', 'normal', 'deprecated')),
  qualifiers      jsonb NOT NULL DEFAULT '{}',
  phenomenon_at   timestamptz,
  result_at       timestamptz,
  stale_after     timestamptz,
  index_tier      text NOT NULL DEFAULT 'hot' CHECK (index_tier IN ('hot', 'warm', 'cold')),
  embed_text_hash text,
  frontmatter     jsonb NOT NULL DEFAULT '{}',
  content_hash    bytea,
  pending         boolean NOT NULL DEFAULT false,
  path            text,
  description     text
);
CREATE UNIQUE INDEX nodes_doc_id  ON nodes (bundle, doc_id) WHERE doc_id IS NOT NULL;
CREATE INDEX nodes_urn_id         ON nodes (urn_id) WHERE urn_id IS NOT NULL;
CREATE INDEX nodes_type           ON nodes (type);
CREATE INDEX nodes_index_tier     ON nodes (index_tier);
CREATE INDEX nodes_phenomenon_at  ON nodes (phenomenon_at) WHERE phenomenon_at IS NOT NULL;
CREATE INDEX nodes_result_at      ON nodes (result_at) WHERE result_at IS NOT NULL;
CREATE INDEX nodes_stale          ON nodes (stale_after) WHERE stale_after IS NOT NULL;
CREATE INDEX nodes_title_trgm     ON nodes USING gin (title gin_trgm_ops);
CREATE INDEX nodes_qualifiers_gin ON nodes USING gin (qualifiers);

CREATE TABLE edges (
  src      text NOT NULL REFERENCES nodes (key) ON DELETE CASCADE,
  dst      text NOT NULL REFERENCES nodes (key) ON DELETE CASCADE,
  kind     text NOT NULL CHECK (kind IN ('ref', 'rel', 'contains', 'source', 'tag')),
  rel      text NOT NULL DEFAULT '',
  inferred boolean NOT NULL DEFAULT false,
  PRIMARY KEY (src, dst, kind, rel)
);
CREATE INDEX edges_dst ON edges (dst);

CREATE TABLE sync_state (
  only_row            boolean PRIMARY KEY DEFAULT true CHECK (only_row),
  last_applied_commit text NOT NULL,
  branch_commit       text,
  applied_at          timestamptz NOT NULL
);

CREATE TABLE validation_issues (
  id         bigserial PRIMARY KEY,
  node_key   text NOT NULL,
  rule       text NOT NULL,
  severity   text NOT NULL CHECK (severity IN ('error', 'warn')),
  message    text NOT NULL,
  checked_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE kg_embeddings (
  node_key        text NOT NULL REFERENCES nodes (key) ON DELETE CASCADE,
  model           text NOT NULL,
  embed_text_hash text NOT NULL,
  index_tier      text NOT NULL DEFAULT 'hot' CHECK (index_tier IN ('hot', 'warm', 'cold')),
  vector          halfvec(1024) NOT NULL,
  updated_at      timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (node_key, model)
);
CREATE INDEX kg_embeddings_hot_hnsw
  ON kg_embeddings USING hnsw (vector halfvec_cosine_ops)
  WHERE index_tier = 'hot';

-- 권한 분리: kg_sync 쓰기, kg_read 읽기 전용 (롤이 있을 때만).
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kg_sync') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO kg_sync;
    GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO kg_sync;
  END IF;
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kg_read') THEN
    GRANT SELECT ON ALL TABLES IN SCHEMA public TO kg_read;
  END IF;
END $$;
