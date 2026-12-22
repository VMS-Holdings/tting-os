-- 수집해서 뽑은 후보가 업무 소식인지 가른 결과 (work · company_life · off_work). NULL 은 아직 가르지 않은 것.
ALTER TABLE knowledge_candidates ADD COLUMN relevance TEXT;

-- 판정에 `duplicate`(이미 저장된 지식을 다시 적은 것)를 더한다. CHECK 는 바꿀 수 없어 표를 옮겨 담는다.
CREATE TABLE knowledge_checks_new (
  id          TEXT PRIMARY KEY,
  a           TEXT NOT NULL,
  b           TEXT NOT NULL,
  verdict     TEXT NOT NULL CHECK (verdict IN ('contradict', 'supersede', 'duplicate', 'scoped_coexist', 'unrelated', 'pending')),
  stage       INTEGER NOT NULL CHECK (stage IN (1, 2, 3)),
  state       TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'resolved')),
  reason      TEXT,
  resolution  TEXT,
  created_at  INTEGER NOT NULL DEFAULT (CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  resolved_at INTEGER,
  confidence  REAL,
  UNIQUE (a, b)
) STRICT;
INSERT INTO knowledge_checks_new (id, a, b, verdict, stage, state, reason, resolution, created_at, resolved_at, confidence)
  SELECT id, a, b, verdict, stage, state, reason, resolution, created_at, resolved_at, confidence FROM knowledge_checks;
DROP TABLE knowledge_checks;
ALTER TABLE knowledge_checks_new RENAME TO knowledge_checks;

-- 모순은 모두 사람에게 묻는다. 묻지 않고 닫아 둔 모순을 다시 연다.
UPDATE knowledge_checks SET stage = 3, state = 'open', resolved_at = NULL
 WHERE verdict = 'contradict' AND state = 'resolved' AND resolution IS NULL
   AND a IN (SELECT 'cand:' || id FROM knowledge_candidates WHERE status = 'disputed');
