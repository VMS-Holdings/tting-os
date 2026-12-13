-- collect: Slack 🤖 맡기기(handoff 활동)를 앱 MCP `slack_handoff` 로 넘긴 기록 (활동 표는 append-only 라 따로 둔다).
CREATE TABLE handoff_push (
  activity_id text PRIMARY KEY REFERENCES activities (id) ON DELETE CASCADE,
  outcome     text NOT NULL,                     -- 앱 응답 outcome (queued · baseline · direct) 또는 'error'
  task_id     text,                              -- 앱 할 일 id
  error       text,
  pushed_at   timestamptz NOT NULL DEFAULT now()
);

-- 자동 트리거 피드 (받은 사람 · 커서).
CREATE INDEX IF NOT EXISTS activities_target ON activities (target_id, seq) WHERE target_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS activities_handoff ON activities (seq) WHERE verb = 'handoff';
