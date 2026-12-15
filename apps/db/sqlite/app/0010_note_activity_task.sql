-- 노트 페이지에서 할 일을 만들면 그 페이지 활동 기록에 task 로 남긴다 (detail = { ref, title }). CHECK 를 바꾸려고 표를 다시 만든다.
CREATE TABLE note_activity_new (
  seq    INTEGER PRIMARY KEY AUTOINCREMENT,
  path   TEXT NOT NULL,
  action TEXT NOT NULL CHECK (action IN ('create', 'save', 'move', 'delete', 'restore', 'purge', 'task')),
  actor  TEXT NOT NULL,
  origin TEXT CHECK (origin IS NULL OR origin IN ('screen', 'process')),
  detail TEXT NOT NULL DEFAULT '{}',
  at     INTEGER NOT NULL
) STRICT;
INSERT INTO note_activity_new (seq, path, action, actor, origin, detail, at)
  SELECT seq, path, action, actor, origin, detail, at FROM note_activity;
DROP TABLE note_activity;
ALTER TABLE note_activity_new RENAME TO note_activity;
CREATE INDEX note_activity_page ON note_activity (path, seq);
