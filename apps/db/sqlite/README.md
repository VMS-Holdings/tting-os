# SQLite 마이그레이션

- 폴더는 원본 파일 하나: `app/` → `~/.tting/data/app.sqlite`(app-server 가 씀), `memory/` → `memory.sqlite`(memory-server 가 씀).
- 이름은 `NNNN_<무엇>.sql`. 번호는 `0001` 부터 빈틈없이 하나씩 올리고, 그 번호가 적용 뒤 `PRAGMA user_version` 이 된다. 빈 번호 · 겹친 번호 · 다른 이름은 빌드가 실패한다(`src/modules/db/build.rs`).
- 이미 낸 파일은 고치지 않는다. 바꿀 것은 다음 번호 파일로 더한다(`ALTER TABLE` · 새 표로 옮겨 담기).
- 앱이 시작할 때 아직 안 돈 번호를 한 트랜잭션으로 모두 적용한다. 쓰던 파일이면 적용 전에 `backup/<날짜>/<파일>.v<옛 번호>.sqlite` 를 남긴다. 실패하면 되돌리고 그 파일을 읽기 전용으로 연다.
- 표는 `STRICT`. 시각은 UTC 밀리초 `INTEGER`, 날짜는 `TEXT`(`YYYY-MM-DD`), JSON · 배열은 `TEXT`, 참거짓은 `INTEGER`(0 · 1). 자주 거르는 JSON 키는 생성 열 + 인덱스.
- 파생 색인(Tantivy · usearch · `index/graph.sqlite`)에 들어가는 표를 바꾸는 쓰기는 같은 트랜잭션에 `outbox` 줄을 쓴다(`tting_task_manager_db::outbox`).
