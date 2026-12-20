-- workspace 를 되살린다 (TNG-5526). 0020 이 지운 열을 다시 더하고 project 참조를 '{workspace}/{project}' 로 돌린다.
-- 0020 뒤에 쌓인 자료는 모두 기본 workspace `default` 의 것이다. 설정 · 폴더는 앱 서버가 켜질 때 같은 이름으로 되돌린다.
ALTER TABLE items ADD COLUMN workspace TEXT NOT NULL DEFAULT 'default';
CREATE INDEX items_workspace ON items (workspace, kind, status);
ALTER TABLE chat_sessions ADD COLUMN workspace TEXT;

UPDATE items SET project = 'default/' || project WHERE project != '' AND instr(project, '/') = 0;
UPDATE runs SET project = 'default/' || project WHERE project != '' AND instr(project, '/') = 0;
UPDATE chat_sessions SET project = 'default/' || project WHERE project != '' AND instr(project, '/') = 0;

ALTER TABLE window_folder_kinds ADD COLUMN workspace TEXT;
UPDATE window_folder_kinds SET workspace = 'default' WHERE name IS NOT NULL;

DROP INDEX window_folders_name;
ALTER TABLE window_folders ADD COLUMN workspace TEXT NOT NULL DEFAULT 'default';
UPDATE window_folders SET project = 'default/' || project WHERE project != '' AND instr(project, '/') = 0;
CREATE UNIQUE INDEX window_folders_name
  ON window_folders (workspace, ifnull(project, ''), ifnull(parent_id, ''), name);

CREATE TABLE window_icon_cells_new (
  workspace TEXT NOT NULL,
  container TEXT NOT NULL,
  entry     TEXT NOT NULL,
  cell_x    INTEGER NOT NULL,
  cell_y    INTEGER NOT NULL,
  PRIMARY KEY (workspace, container, entry)
) STRICT;
INSERT INTO window_icon_cells_new (workspace, container, entry, cell_x, cell_y)
  SELECT 'default', container, entry, cell_x, cell_y FROM window_icon_cells;
DROP TABLE window_icon_cells;
ALTER TABLE window_icon_cells_new RENAME TO window_icon_cells;
