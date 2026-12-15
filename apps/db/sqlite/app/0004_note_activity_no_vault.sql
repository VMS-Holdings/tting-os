-- Note 가 vault 밖(~/.tting/note)으로 옮겨 가 note_activity 에서 vault 를 뺀다. 주인 크레이트는 note. path 는 Note 뿌리 아래 경로.
DROP INDEX note_activity_page;
ALTER TABLE note_activity DROP COLUMN vault;
CREATE INDEX note_activity_page ON note_activity (path, seq);
