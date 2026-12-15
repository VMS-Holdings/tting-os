-- 알림 목록(heading 종). `subject` 는 답해야 하는 일을 가리키고, 그 일이 풀리면 읽음이 된다.
CREATE TABLE notices (
  id         TEXT PRIMARY KEY,
  kind       TEXT NOT NULL,
  key        TEXT NOT NULL,
  vars       TEXT NOT NULL DEFAULT '{}',
  level      TEXT NOT NULL,
  route      TEXT,
  subject    TEXT,
  created_at INTEGER NOT NULL,
  read_at    INTEGER
) STRICT;
CREATE INDEX notices_recent ON notices (created_at DESC);
CREATE INDEX notices_open ON notices (subject) WHERE subject IS NOT NULL AND read_at IS NULL;
