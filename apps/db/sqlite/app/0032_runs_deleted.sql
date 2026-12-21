-- 지운 Run. 되살릴 수 있게 줄은 남긴다.
ALTER TABLE runs ADD COLUMN deleted_at INTEGER;

-- 이미 지운(숨긴) 할 일의 Run 도 지운 것으로 둔다.
UPDATE runs SET deleted_at = (SELECT i.invalid_at FROM items i WHERE i.id = runs.task_id),
       finished_at = CASE WHEN state IN ('queued', 'planning', 'working', 'waiting') THEN updated_at ELSE finished_at END,
       state = CASE WHEN state IN ('queued', 'planning', 'working', 'waiting') THEN 'stopped' ELSE state END,
       waiting_for = NULL
 WHERE EXISTS (SELECT 1 FROM items i WHERE i.id = runs.task_id AND i.invalid_at IS NOT NULL);
