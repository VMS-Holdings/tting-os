-- 04 §4-3: 검증한 레지스트리 원문 · 서명. 읽을 때마다 다시 검증하고, serial 은 역행 거절 기준이다.
CREATE TABLE plugin_registry_cache (
  repo       text PRIMARY KEY,
  serial     bigint NOT NULL,
  body       text NOT NULL,
  signature  text NOT NULL,
  fetched_at timestamptz NOT NULL DEFAULT now()
);
