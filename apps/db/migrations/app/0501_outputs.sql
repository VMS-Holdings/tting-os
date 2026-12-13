-- b06 §4 외부 쓰기 단일 관문.
CREATE TABLE outputs (
  id              text PRIMARY KEY,
  target          text NOT NULL CHECK (target IN ('linear', 'slack')),
  kind            text NOT NULL,        -- linear_create · linear_comment · linear_state · slack_dm
  task_id         text REFERENCES items (id) ON DELETE SET NULL,
  run_id          text,
  account         text,
  payload         jsonb NOT NULL,
  state           text NOT NULL DEFAULT 'queued' CHECK (state IN ('held', 'queued', 'sending', 'sent', 'failed', 'canceled')),
  idempotency_key text NOT NULL UNIQUE,
  attempts        integer NOT NULL DEFAULT 0,
  last_error      text,
  result          jsonb,
  created_at      timestamptz NOT NULL DEFAULT now(),
  sent_at         timestamptz,
  facts_at        timestamptz          -- 출력 사실 추출을 마친 시각
);
CREATE INDEX outputs_queued ON outputs (created_at) WHERE state = 'queued';
