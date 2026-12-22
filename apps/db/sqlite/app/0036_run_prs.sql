-- Run 이 낸 PR. 한 Run 이 PR 을 여럿 내면 모두 남긴다. `runs.pr_url` 은 마지막으로 낸 것이다.
-- state: GitHub 에서 마지막으로 읽은 상태(draft · open · merged · closed). 읽은 적이 없으면 NULL 이다.
CREATE TABLE run_prs (
  run_id     TEXT NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
  url        TEXT NOT NULL,
  state      TEXT CHECK (state IN ('draft', 'open', 'merged', 'closed')),
  checked_at INTEGER,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (run_id, url)
) STRICT;

INSERT OR IGNORE INTO run_prs (run_id, url, created_at)
  SELECT id, rtrim(pr_url, '/'), COALESCE(finished_at, updated_at) FROM runs WHERE pr_url IS NOT NULL AND pr_url != '';
