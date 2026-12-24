-- 이 대화의 Claude CLI 가 센 누적 비용 가운데 `cost_usd` 에 이미 더한 데까지. `--resume` 한 CLI 는 앞 CLI 의 누적에서 이어 센다.
-- NULL 이면 어디까지 더했는지 모른다.
ALTER TABLE chat_sessions ADD COLUMN cli_cost_usd REAL;
