-- 할 일 활동 기록. actor = app(화면) · agent(MCP) · plugin:<id>, origin = 플러그인의 screen · process.
-- 지운 할 일의 기록도 남긴다 (items 를 참조하지 않는다).
CREATE TABLE item_activity (
  seq     INTEGER PRIMARY KEY AUTOINCREMENT,
  item_id TEXT NOT NULL,
  action  TEXT NOT NULL CHECK (action IN ('create', 'update', 'move', 'decide', 'undo', 'finish', 'delete')),
  actor   TEXT NOT NULL,
  origin  TEXT CHECK (origin IS NULL OR origin IN ('screen', 'process')),
  detail  TEXT NOT NULL DEFAULT '{}',
  at      INTEGER NOT NULL
) STRICT;
CREATE INDEX item_activity_item ON item_activity (item_id, seq);
