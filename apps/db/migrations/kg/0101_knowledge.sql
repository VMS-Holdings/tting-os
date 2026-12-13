-- knowledge 크레이트: 얇은 색인 보조 열 · 간선 출처 · 메타 키값.
ALTER TABLE nodes ADD COLUMN IF NOT EXISTS vault text;
ALTER TABLE nodes ADD COLUMN IF NOT EXISTS fact_key text;
ALTER TABLE nodes ADD COLUMN IF NOT EXISTS pinned boolean NOT NULL DEFAULT false;
ALTER TABLE nodes ADD COLUMN IF NOT EXISTS sync_commit text;
CREATE INDEX IF NOT EXISTS nodes_vault ON nodes (vault);
CREATE INDEX IF NOT EXISTS nodes_fact_key ON nodes (fact_key) WHERE fact_key IS NOT NULL;
CREATE INDEX IF NOT EXISTS nodes_desc_trgm ON nodes USING gin (description gin_trgm_ops);

-- sync: vault 파일에서 온 간선 · reaccumulate: 공유 이슈키·fact_key·시맨틱 추론 간선
ALTER TABLE edges ADD COLUMN IF NOT EXISTS origin text NOT NULL DEFAULT 'sync' CHECK (origin IN ('sync', 'reaccumulate'));
CREATE INDEX IF NOT EXISTS edges_origin ON edges (origin);

CREATE TABLE IF NOT EXISTS kg_meta (
  key        text PRIMARY KEY,
  value      jsonb NOT NULL,
  updated_at timestamptz NOT NULL DEFAULT now()
);

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kg_sync') THEN
    GRANT SELECT, INSERT, UPDATE, DELETE ON kg_meta TO kg_sync;
  END IF;
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'kg_read') THEN
    GRANT SELECT ON kg_meta TO kg_read;
  END IF;
END $$;
