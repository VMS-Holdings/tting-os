-- 할 일 활동 기록에 진행 보고(report)와 메모 달기(memo)를 더한다. CHECK 를 바꾸려고 표를 다시 만든다.
CREATE TABLE item_activity_new (
  seq     INTEGER PRIMARY KEY AUTOINCREMENT,
  item_id TEXT NOT NULL,
  action  TEXT NOT NULL CHECK (action IN ('create', 'update', 'move', 'decide', 'undo', 'finish', 'delete', 'report', 'memo')),
  actor   TEXT NOT NULL,
  origin  TEXT CHECK (origin IS NULL OR origin IN ('screen', 'process')),
  detail  TEXT NOT NULL DEFAULT '{}',
  at      INTEGER NOT NULL
) STRICT;
INSERT INTO item_activity_new (seq, item_id, action, actor, origin, detail, at)
  SELECT seq, item_id, action, actor, origin, detail, at FROM item_activity;
DROP TABLE item_activity;
ALTER TABLE item_activity_new RENAME TO item_activity;
CREATE INDEX item_activity_item ON item_activity (item_id, seq);

-- Note 페이지 활동 기록. 주인 크레이트는 vault. path 는 note/ 아래 경로이고 휴지통에 있으면 .trash/<id>.
-- 페이지를 옮기거나 지우거나 되살리면 그 페이지와 하위 페이지의 줄도 새 경로로 옮긴다. 영구 삭제해도 남는다.
CREATE TABLE note_activity (
  seq     INTEGER PRIMARY KEY AUTOINCREMENT,
  vault   TEXT NOT NULL,
  path    TEXT NOT NULL,
  action  TEXT NOT NULL CHECK (action IN ('create', 'save', 'move', 'delete', 'restore', 'purge')),
  actor   TEXT NOT NULL,
  origin  TEXT CHECK (origin IS NULL OR origin IN ('screen', 'process')),
  detail  TEXT NOT NULL DEFAULT '{}',
  at      INTEGER NOT NULL
) STRICT;
CREATE INDEX note_activity_page ON note_activity (vault, path, seq);
