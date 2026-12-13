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
