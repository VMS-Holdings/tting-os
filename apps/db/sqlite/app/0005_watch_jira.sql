-- 감시 대상 종류에 jira(Atlassian 원격 MCP 로 읽는 Jira 이슈)를 더한다. CHECK 는 바꿀 수 없어 표를 옮겨 담는다.
CREATE TABLE watch_refs_new (
  watch_id TEXT NOT NULL REFERENCES watches (id) ON DELETE CASCADE,
  url      TEXT NOT NULL,
  kind     TEXT NOT NULL CHECK (kind IN ('slack', 'notion', 'linear', 'github', 'jira', 'web')),
  checksum TEXT,
  content  TEXT,
  failures INTEGER NOT NULL DEFAULT 0,
  enabled  INTEGER NOT NULL DEFAULT 1,
  PRIMARY KEY (watch_id, url)
) STRICT;
INSERT INTO watch_refs_new (watch_id, url, kind, checksum, content, failures, enabled)
  SELECT watch_id, url, kind, checksum, content, failures, enabled FROM watch_refs;
DROP TABLE watch_refs;
ALTER TABLE watch_refs_new RENAME TO watch_refs;
