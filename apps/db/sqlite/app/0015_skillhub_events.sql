-- 「사용 기록」: 스킬 · MCP 를 쓴 한 번마다 한 줄. 같은 호출을 여러 파일에서 읽어도 `call_id` 로 한 줄만 남는다.
-- `provider` 는 skillhub 의 에이전트 id 이거나, 전용 MCP 로 알려 온 다른 AI 의 이름이다.
CREATE TABLE skillhub_events (
  id           INTEGER PRIMARY KEY,
  provider     TEXT NOT NULL,
  call_id      TEXT NOT NULL,
  kind         TEXT NOT NULL CHECK (kind IN ('skill', 'mcp')),
  name         TEXT NOT NULL,
  tool         TEXT NOT NULL DEFAULT '',
  at           INTEGER NOT NULL,
  result_chars INTEGER NOT NULL DEFAULT 0,
  UNIQUE (provider, call_id)
) STRICT;
CREATE INDEX skillhub_events_at ON skillhub_events (at);

-- 기록이 그 스킬 · 서버 몫으로 표시한 토큰의 날짜별 합. 호출 수는 skillhub_events 에서 센다.
CREATE TABLE skillhub_tokens (
  provider           TEXT NOT NULL,
  kind               TEXT NOT NULL CHECK (kind IN ('skill', 'mcp')),
  name               TEXT NOT NULL,
  day                TEXT NOT NULL,
  input_tokens       INTEGER NOT NULL DEFAULT 0,
  output_tokens      INTEGER NOT NULL DEFAULT 0,
  cache_write_tokens INTEGER NOT NULL DEFAULT 0,
  cache_read_tokens  INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (provider, kind, name, day)
) STRICT;

-- 사용을 hook 으로 알려 오는 에이전트의 hook 을 사람이 껐는가. 줄이 없으면 켠 것이다.
CREATE TABLE skillhub_hooks (
  provider TEXT PRIMARY KEY,
  wanted   INTEGER NOT NULL
) STRICT;

-- 날짜별 합계만 있던 기록은 처음부터 다시 읽어 한 번마다 한 줄로 채운다.
DROP TABLE skillhub_usage;
DELETE FROM skillhub_files;
ALTER TABLE skillhub_files RENAME COLUMN last_msg TO carry;
