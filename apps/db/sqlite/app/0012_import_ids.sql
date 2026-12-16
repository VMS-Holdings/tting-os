-- 가져온 레코드의 원래 id → 이 컴퓨터의 id. 같은 항목이 이미 다른 id 로 있을 때만 남긴다.
CREATE TABLE import_ids (
  record TEXT NOT NULL,
  given  TEXT NOT NULL,
  id     TEXT NOT NULL,
  PRIMARY KEY (record, given)
) STRICT;
