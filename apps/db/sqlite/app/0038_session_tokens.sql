-- 대화 · Run 세션이 지금까지 쓴 토큰(tokens_*)과 마지막으로 잰 문맥(context_*: 크기 · 한도 · 구성 JSON).
-- cli_tokens_* 는 이 대화의 Claude 기록에 쌓인 토큰 가운데 tokens_* 에 이미 더한 데까지다 (비용의 cli_cost_usd 와 같은 쓰임).
-- 턴 중간에 끝난 CLI 는 쓴 양을 알려 주지 못해 기록에서 읽어 그 차이를 더한다. NULL 이면 아직 한 번도 맞추지 않았다.
ALTER TABLE chat_sessions ADD COLUMN tokens_input INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chat_sessions ADD COLUMN tokens_output INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chat_sessions ADD COLUMN tokens_cache_write INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chat_sessions ADD COLUMN tokens_cache_read INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chat_sessions ADD COLUMN cli_tokens_input INTEGER;
ALTER TABLE chat_sessions ADD COLUMN cli_tokens_output INTEGER;
ALTER TABLE chat_sessions ADD COLUMN cli_tokens_cache_write INTEGER;
ALTER TABLE chat_sessions ADD COLUMN cli_tokens_cache_read INTEGER;
ALTER TABLE chat_sessions ADD COLUMN context_tokens INTEGER;
ALTER TABLE chat_sessions ADD COLUMN context_max INTEGER;
ALTER TABLE chat_sessions ADD COLUMN context_parts TEXT;
