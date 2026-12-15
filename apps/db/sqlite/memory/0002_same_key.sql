-- 같은 일정 · 메일이 두 길로 들어온 것을 iCal UID · Message-ID 로 찾는다.
CREATE INDEX items_ical_key ON items (json_extract(meta, '$.ical_key')) WHERE json_extract(meta, '$.ical_key') IS NOT NULL;
CREATE INDEX items_message_id ON items (json_extract(meta, '$.message_id')) WHERE json_extract(meta, '$.message_id') IS NOT NULL;
