-- 「스킬」 화면: 코딩 에이전트 기록에서 센 스킬 · MCP 사용량과 모델 평가.
-- 기록 파일마다 읽은 자리. `offset` 은 마지막으로 끝까지 읽은 줄의 끝이다.
CREATE TABLE skillhub_files (
  path     TEXT PRIMARY KEY,
  provider TEXT NOT NULL,
  size     INTEGER NOT NULL,
  mtime    INTEGER NOT NULL,
  offset   INTEGER NOT NULL,
  last_msg TEXT
) STRICT;

-- 스킬은 `tool = ''`. MCP 는 도구마다 호출 수를, 서버 줄(`tool = ''`)에 그 서버 몫의 토큰을 둔다.
CREATE TABLE skillhub_usage (
  provider           TEXT NOT NULL,
  kind               TEXT NOT NULL CHECK (kind IN ('skill', 'mcp')),
  name               TEXT NOT NULL,
  tool               TEXT NOT NULL DEFAULT '',
  day                TEXT NOT NULL,
  calls              INTEGER NOT NULL DEFAULT 0,
  input_tokens       INTEGER NOT NULL DEFAULT 0,
  output_tokens      INTEGER NOT NULL DEFAULT 0,
  cache_write_tokens INTEGER NOT NULL DEFAULT 0,
  cache_read_tokens  INTEGER NOT NULL DEFAULT 0,
  result_chars       INTEGER NOT NULL DEFAULT 0,
  last_at            INTEGER,
  PRIMARY KEY (provider, kind, name, tool, day)
) STRICT;

-- MCP 서버의 보이는 이름 (`claude_ai_Linear` → `claude.ai Linear`).
CREATE TABLE skillhub_names (
  provider TEXT NOT NULL,
  name     TEXT NOT NULL,
  display  TEXT NOT NULL,
  PRIMARY KEY (provider, name)
) STRICT;

-- 모델 평가. `hash` 는 평가할 때의 스킬 폴더 내용 해시다.
CREATE TABLE skillhub_reviews (
  key    TEXT PRIMARY KEY,
  hash   TEXT NOT NULL,
  model  TEXT NOT NULL,
  at     INTEGER NOT NULL,
  result TEXT NOT NULL
) STRICT;
