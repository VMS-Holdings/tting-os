-- workspace 를 없앤다 (TNG-5521). 할 일 · 대화 · 폴더가 한 목록이 된다.
-- project 참조 'workspace/project' 는 앱 서버가 켜질 때 옛 설정을 보고 project 이름으로 바꾼다.
DROP INDEX items_workspace;
ALTER TABLE items DROP COLUMN workspace;
ALTER TABLE chat_sessions DROP COLUMN workspace;

-- 같은 이름 · 이모지로 workspace 마다 만든 폴더 종류는 하나로 합친다.
UPDATE window_folders SET kind = (
  SELECT min(o.id) FROM window_folder_kinds o, window_folder_kinds k
   WHERE k.id = window_folders.kind AND o.workspace IS NOT NULL AND o.name IS k.name AND o.emoji = k.emoji
) WHERE kind IN (SELECT id FROM window_folder_kinds WHERE workspace IS NOT NULL);
DELETE FROM window_folder_kinds WHERE workspace IS NOT NULL AND id NOT IN (
  SELECT min(id) FROM window_folder_kinds WHERE workspace IS NOT NULL GROUP BY name, emoji
);
ALTER TABLE window_folder_kinds DROP COLUMN workspace;

-- project 없는 맨 위 폴더는 이름이 겹치면 뒤의 것에 workspace 이름을 붙인다.
DROP INDEX window_folders_name;
UPDATE window_folders SET name = name || ' (' || workspace || ')'
 WHERE parent_id IS NULL AND project IS NULL AND EXISTS (
   SELECT 1 FROM window_folders o
    WHERE o.parent_id IS NULL AND o.project IS NULL AND o.name = window_folders.name
      AND o.workspace != window_folders.workspace AND o.rowid < window_folders.rowid
 );
ALTER TABLE window_folders DROP COLUMN workspace;
CREATE UNIQUE INDEX window_folders_name
  ON window_folders (ifnull(project, ''), ifnull(parent_id, ''), name);

CREATE TABLE window_icon_cells_new (
  container TEXT NOT NULL,
  entry     TEXT NOT NULL,
  cell_x    INTEGER NOT NULL,
  cell_y    INTEGER NOT NULL,
  PRIMARY KEY (container, entry)
) STRICT;
INSERT OR IGNORE INTO window_icon_cells_new (container, entry, cell_x, cell_y)
  SELECT container, entry, cell_x, cell_y FROM window_icon_cells ORDER BY rowid;
DROP TABLE window_icon_cells;
ALTER TABLE window_icon_cells_new RENAME TO window_icon_cells;
