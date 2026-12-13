-- runs: 예약 프롬프트 작업 (b01 §3-6).
CREATE TABLE batch_jobs (
  id         text PRIMARY KEY,
  title      text NOT NULL,
  prompt     text NOT NULL,
  recur      jsonb NOT NULL,
  model      text,
  effort     text,
  tools      text NOT NULL DEFAULT 'read' CHECK (tools IN ('none', 'read')),
  notify     boolean NOT NULL DEFAULT true,
  enabled    boolean NOT NULL DEFAULT true,
  last_at    timestamptz,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE batch_job_runs (
  id          text PRIMARY KEY,
  job_id      text NOT NULL REFERENCES batch_jobs (id) ON DELETE CASCADE,
  state       text NOT NULL CHECK (state IN ('running', 'done', 'failed', 'skipped')),
  origin      text NOT NULL DEFAULT 'schedule' CHECK (origin IN ('schedule', 'manual')),
  output      text,
  error       text,
  cost_usd    double precision,
  started_at  timestamptz NOT NULL DEFAULT now(),
  finished_at timestamptz
);
CREATE INDEX batch_job_runs_job ON batch_job_runs (job_id, started_at DESC);
