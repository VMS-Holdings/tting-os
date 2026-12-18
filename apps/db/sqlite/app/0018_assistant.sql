-- AI 비서가 연 일반 대화. 이 표에 있는 대화에는 비서 규칙(이름 · persona)을 더 붙인다.
CREATE TABLE assistant_sessions (
  session_id TEXT PRIMARY KEY,
  at         INTEGER NOT NULL
) STRICT;
