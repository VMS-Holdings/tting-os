-- 반복 예약은 recur · last_at 만 쓴다. 옛 weekly 칸을 recur 로 옮기고 지운다.
UPDATE run_schedules
   SET recur = jsonb_build_object('kind', 'weekly', 'weekdays', to_jsonb(weekdays), 'at_minute', at_minute)
 WHERE recur IS NULL;
UPDATE run_schedules
   SET last_at = GREATEST(
         last_at,
         (last_fired + at_minute * interval '1 minute') AT TIME ZONE 'UTC',
         (last_skipped + at_minute * interval '1 minute') AT TIME ZONE 'UTC')
 WHERE last_fired IS NOT NULL OR last_skipped IS NOT NULL;
ALTER TABLE run_schedules
  ALTER COLUMN recur SET NOT NULL,
  DROP COLUMN weekdays,
  DROP COLUMN at_minute,
  DROP COLUMN last_fired,
  DROP COLUMN last_skipped;
