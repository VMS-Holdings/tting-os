-- 앱 이름이 tting-os 에서 tting-task-manager 로 바뀌었다 (TNG-5535). 사용 기록에 남은 앱 자신의 MCP 서버(앱 · memory · work · connect)와
-- 전용 스킬의 이름을 새 이름으로 고쳐 기록이 한 줄로 이어지게 한다. 사용자가 등록한 플러그인 MCP(tting-os-<이름>)는 등록한 이름 그대로 둔다.
UPDATE skillhub_events SET name = 'tting-task-manager' || substr(name, 9)
  WHERE name IN ('tting-os', 'tting-os-memory', 'tting-os-work', 'tting-os-connect');

INSERT INTO skillhub_tokens (provider, kind, name, day, input_tokens, output_tokens, cache_write_tokens, cache_read_tokens)
  SELECT provider, kind, 'tting-task-manager' || substr(name, 9), day, input_tokens, output_tokens, cache_write_tokens, cache_read_tokens
  FROM skillhub_tokens
  WHERE name IN ('tting-os', 'tting-os-memory', 'tting-os-work', 'tting-os-connect')
  ON CONFLICT (provider, kind, name, day) DO UPDATE SET
    input_tokens = input_tokens + excluded.input_tokens,
    output_tokens = output_tokens + excluded.output_tokens,
    cache_write_tokens = cache_write_tokens + excluded.cache_write_tokens,
    cache_read_tokens = cache_read_tokens + excluded.cache_read_tokens;
DELETE FROM skillhub_tokens WHERE name IN ('tting-os', 'tting-os-memory', 'tting-os-work', 'tting-os-connect');

DELETE FROM skillhub_names WHERE name IN ('tting-os', 'tting-os-memory', 'tting-os-work', 'tting-os-connect');
