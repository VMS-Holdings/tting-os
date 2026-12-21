-- 할 일 방의 칸 배치 (JSON 트리). 화면만 읽는다.
CREATE TABLE task_layouts (
  task_id    TEXT PRIMARY KEY REFERENCES items (id) ON DELETE CASCADE,
  layout     TEXT NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT;
