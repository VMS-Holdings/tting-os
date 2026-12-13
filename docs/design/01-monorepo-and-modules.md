# 01 — 모노레포 · 모듈 구조

> Universe 와 같은 **모노레포 + 단일 책임 모듈** 방식이다. 한 레포 안에 Rust Cargo 워크스페이스와 pnpm 워크스페이스가 같이 있고, 모듈(크레이트 · 패키지)마다 주인이 정해져 있다. 모듈은 계층 아래로만 의존한다.

## 1. 레포 레이아웃

```text
tting-os/                          # 공개 레포 VMS-Holdings/tting-os
├── README.md · CLAUDE.md · AGENTS.md
├── docs/design/                   # 이 설계서
├── .github/workflows/             # ci · app-release · secret-scan (08)
├── .gitignore · .gitleaks.toml
└── apps/
    ├── Cargo.toml · rust-toolchain.toml · clippy.toml
    ├── package.json · pnpm-workspace.yaml · pnpm-lock.yaml
    ├── config.example.yml         # 비밀 없는 예시. 첫 실행에 ~/.tting-os/config.yml 로 복사
    ├── db/migrations/{app,memory,kg}/NNNN_*.sql
    ├── ontology/memory-schema.yaml
    ├── locales/<lang>/<ns>.json   # 7개 언어 문구 (06)
    ├── skills/<맥락>/<이름>/SKILL.md
    ├── docs/<slug>/index.md       # 앱 안 도움말 (7개 언어: index.<lang>.md)
    ├── scripts/                   # version · package · sidecars(postgres) · i18n
    └── src/
        ├── apps/
        │   ├── app-server/        # tting-os-app-server  :7990
        │   ├── memory-server/     # tting-os-memory-server :7991
        │   ├── cli/               # tting-os (RPC 클라이언트 · plugin-mcp 심 · 오프라인 명령)
        │   ├── desktop/           # Tauri v2 (src-tauri = Rust 메인, src = React 렌더러)
        │   └── design/            # 디자인 시스템 둘러보기
        ├── modules/               # 아래 §2
        └── plugins/
            ├── sdk/               # tting-os-plugin-sdk (Rust) + @tting-os/plugin-sdk (TS)
            └── hello/             # 시험용 예제. 배포하지 않는다
```

커밋하지 않는 것: `apps/target/` · `node_modules/` · `dist/` · `apps/config.yml` · `apps/binaries/`(사이드카) · `*.local.*`. `.gitignore` 정본은 레포 루트.

## 2. 모듈 계층

```text
[L0 공용 — 계약 고정]   base · platform · config · secrets · i18n · db · scrub · skills · mcp · server-kit · runtime · model · testkit
[L1 수집 · 기억]        store · collect · enrich · vault · knowledge · search
[L2 앱 · 확장]          app · chat · runs · outputs · watch · plugins · market · tting · accounts · connect · doctor · eval
[화면]                  ui (@tting-os/ui) · desktop · design
```

Universe 에서 그대로 오는 모듈: `base config db scrub skills mcp server-kit runtime model testkit store collect enrich vault knowledge search app chat runs outputs watch plugins accounts connect doctor eval ui`. 이름 접두사만 `universe-` → `tting-os-` 로 바꾼다.

tting-os 에서 새로 생기거나 크게 바뀌는 모듈:

| 모듈 | 크레이트 | 책임 | 계층 |
|---|---|---|---|
| **platform** | `tting-os-platform` | OS 차이를 한곳에 가둔다: 경로, 자동 시작, 프로세스 트리 종료, 파일 권한, 기본 셸, PATH 보강, 브라우저 열기. 다른 모듈은 `cfg(target_os)` 를 쓰지 않는다 | L0 |
| **secrets** | `tting-os-secrets` | OS 키 저장소 읽기 · 쓰기 · 지우기 · 목록. 비밀을 다루는 유일한 모듈 | L0 |
| **i18n** | `tting-os-i18n` | `locales/` 를 읽어 서버 쪽 문구(알림 · 오류 · 도움말 · 메일)를 만든다. TS 쪽은 같은 JSON 을 `@tting-os/i18n` 이 읽는다 | L0 |
| **db** (변경) | `tting-os-db` | 내장 Postgres 사이드카 기동 · 정지 · 업그레이드 + 외부 Postgres 연결. 마이그레이션 | L0 |
| **tting** | `tting-os-tting` | tting 서비스 HTTP 어댑터. 로그인(OAuth) · 토큰 갱신 · 마켓 · 클라우드 실행 호출. **좁은 포트 인터페이스**만 선언한다(03 §3) | L2 |
| **market** | `tting-os-market` | 상품 캐시 · 검색 · 설치 · 업데이트 알림 · 요구사항 해소 · 설치 기록. tting 모듈을 통해서만 원격을 부른다 | L2 |
| **plugins** (변경) | `tting-os-plugins` | GitHub 레지스트리 · 서명 검증 · 자산 내려받기 · 프로세스 호스트 · 다국어 매니페스트 | L2 |
| **accounts** (변경) | `tting-os-accounts` | 서드파티 MCP OAuth(CIMD · DCR · 공용 연결 · 내 앱) · 계정 목록 | L2 |

## 3. 소유권 (주인만 SQL 을 쓴다)

Universe 표는 그대로다(app · chat · runs · knowledge · outputs/watch/plugins · store/collect/enrich). 새 표:

| 크레이트 | DB | 표 | 마이그레이션 번호 구간 |
|---|---|---|---|
| market | app | `market_cache`, `market_installs`, `market_install_resources`, `market_runs` | `06xx` |
| accounts | app | `oauth_clients` (비밀 아닌 클라이언트 메타만) | `07xx` |
| plugins | app | `plugin_registry_cache` | `05xx` (기존 outputs/watch/plugins 구간) |

- 다른 영역의 표가 필요하면 그 크레이트의 `pub` 함수를 부른다.
- 이미 있는 마이그레이션은 고치지 않는다. 바꿀 때는 ALTER 마이그레이션을 더한다.
- 비밀값을 담는 열은 어느 표에도 없다. 토큰이 필요한 행은 키 저장소 항목 이름(`secret_ref`)만 가진다.

## 4. 공용 계층 계약

Universe 계약을 그대로 쓴다(`Ctx`, `rpc(ctx)`, `tools(ctx, reg)`, `spawn_loops(ctx)`, `AppError` 6종, `ToolOutput::new(요약, 결과)` 2블록 응답, `edit_config_file(paths, revision, ops)`, `every_setting`). 더하는 것:

```rust
// tting-os-runtime::Ctx 에 더한다
pub struct Ctx {
    pub paths: Paths,                 // platform::paths() 결과. 하드코딩 경로 금지
    pub secrets: Arc<dyn SecretStore>, // 02 §3
    pub i18n: Arc<Catalog>,           // 06 §3. ctx.t(lang, "market.installed", &vars)
    // …Universe 필드 그대로
}

// tting-os-secrets
#[async_trait]
pub trait SecretStore: Send + Sync {
    async fn get(&self, key: &SecretKey) -> AppResult<Option<SecretString>>;
    async fn set(&self, key: &SecretKey, value: SecretString) -> AppResult<()>;
    async fn delete(&self, key: &SecretKey) -> AppResult<()>;
    async fn list(&self, prefix: &str) -> AppResult<Vec<SecretKey>>; // 값은 돌려주지 않는다
}
// SecretString 은 Debug · Display · Serialize 를 구현하지 않는다 (로그 · 응답 유출 차단)
```

## 5. 데스크톱 ↔ 서버 RPC (`POST /agent/call`)

Universe RPC 목록(app · chat · runs · knowledge · search · vault · accounts · outputs · watch · plugins · settings · doctor · eval)은 그대로다. 인자 · 반환은 snake_case JSON, 목록은 `{ items }`. 더하거나 바뀌는 것만 적는다.

### settings (변경)
- `settings.get {}` → `{ raw, revision, paths, language, languages:[7], models, vaults, secrets:[{ key, kind, set:bool, updated_at }] }` — 비밀은 **있는지만** 알려 준다
- `settings.set_language { language }` — `en|ja|zh-Hans|ko|es|fr|pt-BR`
- `settings.set_secret { key, value }` · `settings.delete_secret { key }` — 값은 요청 본문으로만 받고 응답 · 로그 · 이벤트에 싣지 않는다
- `settings.set_ports { app, memory, db }` → `{ restart_required }`
- `settings.export { include_secrets:false }` → 이주용 묶음. 비밀은 빼고 "다시 입력할 항목" 목록만 넣는다

### tting (새)
- `tting.status {}` → `{ signed_in, user:{ id, name, email }?, workspace?, api_url, region }`
- `tting.sign_in {}` → `{ url }` — 화면이 브라우저로 연다. 끝나면 이벤트 `changed {scope:'tting'}`
- `tting.sign_out {}` · `tting.switch_workspace { workspace_id }`

### market (새, 03)
- `market.home { cursor? }` → `{ sections:[{ key, title, items: Sku[] }], next_cursor? }`
- `market.search { q?, kind?, category?, sort?: 'popular'|'recent', cursor? }` → `{ items: Sku[], next_cursor? }`
- `market.detail { sku_id }` → `{ sku, version, requirements[], sale_modes[], installed? }`
- `market.install { sku_id, mode:'local'|'cloud', resolutions:[{ requirement_key, action:'pick'|'create'|'skip'|'bundle', target? }] }` → `{ install }`
- `market.installs {}` → `{ items }` · `market.uninstall { install_id }` · `market.check_updates {}` → `{ items:[{ install_id, from, to }] }`
- `market.run { sku_id, inputs }` → `{ run }` — 클라우드 실행(1회 사용 · 바로 사용). 결과는 이벤트 `market_run`
- `market.subscriptions {}` · `market.unsubscribe { subscription_id }` — 결과 받아보기형

### plugins (변경, 04)
- `plugins.catalog {}` → `{ items:[{ id, name, description, latest, platforms[], installed?, delisted }], registry:{ version, signed_at, repo } }`
- `plugins.install { id, version? }` · `plugins.update { id }` · `plugins.toggle { id, enabled }` · `plugins.auto_update { id, on }` · `plugins.remove { id }`
- `plugins.configure { id, key, value|null, revision }` — `type:'secret'` 는 거절하고 `plugins.set_secret` 으로만
- `plugins.set_secret { id, key, value }` · `plugins.delete_secret { id, key }`
- `plugins.mcp_command { id, client:'claude'|'codex'|'gemini'|'generic' }` → `{ command }` — 이 컴퓨터 기준 등록 명령

### accounts (변경, 05)
- `accounts.providers {}` → `{ items:[{ id, name, mcp_url, methods:['cimd'|'dcr'|'tting'|'own_app'|'device'], connected:[...] }] }`
- `accounts.connect { provider, method?, vault?, account? }` → `{ url }` 또는 `{ device:{ user_code, verification_uri } }`
- `accounts.add_custom_mcp { name, url }` → `{ provider }` — 사용자가 주소만 넣으면 OAuth 발견부터 시작
- `accounts.set_own_app { provider, client_id, client_secret? }` — `client_secret` 은 키 저장소로
- `accounts.remove { name }`

이벤트 종류: Universe 의 `chat` · `run` · `task` · `notice` · `changed` 에 `market_run`(`{ run, sku_id, state }`) 을 더한다. `notice.text` 는 이미 번역된 문구가 아니라 `{ key, vars }` 를 싣고 화면이 번역한다(06 §3).

## 6. MCP 끝점

Universe 와 같다(`/mcp` · `/mcp/work` · `/mcp/connect` · memory `/mcp`). 포트만 7990/7991 기본이고 Settings 에서 바꾼다. `/mcp/connect` 에 마켓 도구 셋을 더한다: `search_market` · `get_market_item` · `run_market_item`(승인 카드 필수, 03 §6). 설치 도구는 MCP 로 내놓지 않는다 — 설치는 사람이 화면에서 한다.

## 7. 코드 규칙

Universe `CONVENTIONS.md` 를 그대로 따르고 셋을 더한다.

1. `cfg(target_os = …)` 는 `platform` 크레이트 밖에서 쓰지 않는다. clippy 사용자 lint 대신 CI 의 `scripts/check-cfg.sh` 가 grep 으로 막는다.
2. 화면 · 서버 문구는 `t("ns.key")` 로만. 문자열 리터럴을 화면에 쓰면 `@tting-os/eslint-plugin` 규칙 `no-literal-ui-text` 가 막는다.
3. 비밀은 `SecretString` 으로만 들고 다닌다. `String` 으로 바꾸는 `expose()` 는 HTTP 헤더를 만드는 자리에서만 부른다.
