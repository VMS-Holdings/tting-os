-- 「실험 & 테스트」의 프롬프트 실험. `id` 는 `area:<영역>` · `role:<역할>`, `body` 는 바꾼 목표 · 모델 · 후보 · 문제다.
CREATE TABLE lab_benches (
  id   TEXT PRIMARY KEY,
  body TEXT NOT NULL
) STRICT;

-- 답 하나와 그 점수. `mark` 는 답과 점수를 정하는 글(지침 · 문제 · 채점 기준)의 해시라, 글이 바뀌면 옛 점수는 저절로 빠진다.
CREATE TABLE lab_runs (
  bench  TEXT NOT NULL,
  mark   TEXT NOT NULL,
  model  TEXT NOT NULL,
  turn   INTEGER NOT NULL,
  score  INTEGER,
  reason TEXT NOT NULL DEFAULT '',
  output TEXT NOT NULL DEFAULT '',
  error  TEXT,
  at     INTEGER NOT NULL,
  PRIMARY KEY (bench, mark, model, turn)
) STRICT;
