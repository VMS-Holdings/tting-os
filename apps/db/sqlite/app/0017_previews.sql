-- 결과물(문서 · HTML · PDF · 그림)과 그 코멘트. 옛 시안 코멘트는 Run 의 시안 HTML 결과물에 잇는다.
CREATE TABLE previews (
  id         TEXT PRIMARY KEY,
  task_id    TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  run_id     TEXT REFERENCES runs (id) ON DELETE SET NULL,
  session_id TEXT REFERENCES chat_sessions (id) ON DELETE SET NULL,
  path       TEXT NOT NULL,
  kind       TEXT NOT NULL CHECK (kind IN ('doc', 'html', 'pdf', 'image', 'other')),
  origin     TEXT NOT NULL CHECK (origin IN ('handed', 'found')),
  seq        INTEGER,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  UNIQUE (task_id, path)
) STRICT;
CREATE INDEX previews_run ON previews (run_id);

INSERT OR IGNORE INTO previews (id, task_id, run_id, session_id, path, kind, origin, created_at, updated_at)
  SELECT 'pv' || lower(hex(randomblob(10))), task_id, id, session_id, preview, 'html', 'handed', updated_at, updated_at
  FROM runs WHERE preview IS NOT NULL AND preview != '';

CREATE TABLE preview_comments_new (
  id           TEXT PRIMARY KEY,
  task_id      TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  n            INTEGER NOT NULL,
  preview_id   TEXT REFERENCES previews (id) ON DELETE CASCADE,
  run_id       TEXT REFERENCES runs (id) ON DELETE SET NULL,
  anchor       TEXT,
  quote        TEXT,
  page         INTEGER,
  rect         TEXT,
  mark         TEXT CHECK (mark IS NULL OR mark IN ('pin', 'rect', 'text')),
  body         TEXT NOT NULL,
  sent_at      INTEGER,
  sent_to      TEXT,
  answer_state TEXT CHECK (answer_state IS NULL OR answer_state IN ('addressed', 'declined')),
  answer       TEXT,
  answered_at  INTEGER,
  created_at   INTEGER NOT NULL,
  UNIQUE (task_id, n)
) STRICT;
INSERT INTO preview_comments_new (id, task_id, n, preview_id, run_id, anchor, quote, body, sent_at, sent_to, created_at)
  SELECT c.id, c.task_id, c.n,
    (SELECT p.id FROM previews p JOIN runs r ON r.id = c.run_id WHERE p.task_id = c.task_id AND p.path = r.preview),
    c.run_id, c.anchor, c.quote, c.body, c.sent_at, c.sent_to, c.created_at
  FROM preview_comments c;
DROP TABLE preview_comments;
ALTER TABLE preview_comments_new RENAME TO preview_comments;
CREATE INDEX preview_comments_run ON preview_comments (run_id);
CREATE INDEX preview_comments_preview ON preview_comments (preview_id);
