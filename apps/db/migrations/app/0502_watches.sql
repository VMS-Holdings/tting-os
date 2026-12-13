-- b06 §5 Trigger · Watch.
CREATE TABLE watches (
  id           text PRIMARY KEY,
  task_id      text NOT NULL REFERENCES items (id) ON DELETE CASCADE,
  schedule     text NOT NULL DEFAULT 'hourly',   -- 'hourly' · 'daily@HH:MM' · 'every:<minutes>'
  state        text NOT NULL DEFAULT 'wait' CHECK (state IN ('wait', 'pause', 'done', 'delete')),
  auto         boolean NOT NULL DEFAULT false,
  next_due     timestamptz,
  last_checked timestamptz,
  last_skipped timestamptz,
  last_changed timestamptz,
  last_error   text,
  created_at   timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX watches_task ON watches (task_id);

CREATE TABLE watch_refs (
  watch_id  text NOT NULL REFERENCES watches (id) ON DELETE CASCADE,
  url       text NOT NULL,
  kind      text NOT NULL CHECK (kind IN ('slack', 'notion', 'linear', 'github', 'web')),
  checksum  text,
  content   text,
  failures  integer NOT NULL DEFAULT 0,
  enabled   boolean NOT NULL DEFAULT true,
  PRIMARY KEY (watch_id, url)
);

CREATE TABLE watch_links (
  watch_id   text NOT NULL REFERENCES watches (id) ON DELETE CASCADE,
  url        text NOT NULL,
  first_seen timestamptz NOT NULL DEFAULT now(),
  read_at    timestamptz,
  summary    text,
  error      text,
  PRIMARY KEY (watch_id, url)
);

CREATE TABLE watch_checks (
  id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  watch_id   text NOT NULL REFERENCES watches (id) ON DELETE CASCADE,
  checked_at timestamptz NOT NULL DEFAULT now(),
  changed    boolean NOT NULL,
  model_used boolean NOT NULL DEFAULT false,
  note       text
);
