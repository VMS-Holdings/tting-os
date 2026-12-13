# 03 — Marketplace

> 마켓플레이스의 **상품은 tting 서비스에서 받아 온다.** tting-os 는 상품을 만들거나 심사하지 않는다. 받아서 보여 주고, 사용자가 고른 판매 형태에 따라 **내 컴퓨터에 설치하거나 tting 에서 실행**한다.
> 플러그인(실행 코드)은 마켓 경로로 오지 않는다(04). 상품이 플러그인을 필요로 하면 요구사항으로 가리킬 뿐이다.

## 1. 용어

tting 마켓 도메인의 용어를 그대로 쓴다.

| 용어 | 뜻 |
|---|---|
| **SKU (상품)** | 팔리는 단위. 종류 `AGENT` · `SKILL` · `WORKFLOW`, 그리고 여럿을 담은 **묶음**(Agent 여럿 · Workflow 여럿 · 섞음) |
| **버전(회차)** | 상품의 발행 회차. 심사를 통과한 현재 회차 하나만 받는다 |
| **스냅샷** | 회차에 고정된 정의의 사본(에이전트 프롬프트 · 스킬 파일 · 워크플로 그래프 · 트리거) |
| **요구사항** | 상품이 필요로 하는 리소스(`AGENT` · `MCP_SERVER` · `SKILL` · `KNOWLEDGE` · `WORKFLOW` + tting-os 가 더하는 `PLUGIN`). 스냅샷은 리소스 id 대신 `requirement_key` 를 가리킨다 |
| **리소스 해소** | 설치할 때 요구사항을 무엇으로 채웠는지: `PRIMARY` · `BUNDLED` · `PICKED` · `CREATED` · `UNRESOLVED` |
| **판매 형태** | 아래 §2 |

## 2. 판매 형태와 tting-os 의 실행 경로

tting 정책의 판매 형태를 tting-os 에서 어디서 돌리는지로 나눈다.

| 판매 형태 | 사용자에게 | tting-os 에서 | 프롬프트 · 스킬 파일이 내 컴퓨터에 오나 |
|---|---|---|---|
| **1회 사용** | 한 번 실행권을 사서 결과를 받는다 | `market.run` → tting 이 실행, 결과만 받아 Artifact 로 저장 | 오지 않는다 |
| **바로 사용 · 결과 받아보기** | 산 상품을 마켓에서 바로 쓰거나, 정해진 주기로 결과를 받는다 | tting 이 실행. 구독이면 결과가 오면 Today 에 카드 · 알림 | 오지 않는다 |
| **설치형 (로컬 설치)** | 설정을 내 쪽으로 가져와 쓴다 | 스냅샷을 로컬 Agent · Skill · Workflow 로 **복제**하고 내 모델 · 내 MCP 로 실행 | 온다 |
| **fork** | 내 계정에 사본을 두고 고친다 | 로컬 설치 + 편집 허용 플래그 | 온다 (정책 미정 — backlog) |

규칙:

1. 상품마다 tting 이 내려 주는 `sale_modes[]` 와 `local_install: allowed | denied` 를 그대로 따른다. tting 정책상 받은 상품의 프롬프트 · 단계 지시문 · 스킬 파일은 비공개이므로 **`local_install` 의 기본값은 `denied`** 이다. `allowed` 는 tting 오피셜 상품이나 판매자가 공개에 동의한 상품에만 tting 이 붙인다. tting-os 는 이 값을 스스로 바꾸지 않는다.
2. `local_install: denied` 상품도 목록 · 상세 · 클라우드 실행은 된다(Settings `market.show_cloud_only`).
3. 로컬 설치본은 원본과 독립이다. 원본이 바뀌어도 자동으로 따라가지 않고 "새 버전" 알림만 띄운다. 반영은 재설치(새 사본)다.
4. 결제는 tting-os 안에서 하지 않는다. 유료 상품의 구매 · 포인트 충전은 tting 웹으로 연다(`open_url`). 산 뒤에는 tting 이 권한(`entitlements`)을 내려 준다.

## 3. tting 서비스 연동 (`tting-os-tting` 모듈)

### 3-1. 경계

- 공개 표면 `api.tting.ai` 하나만 부른다. 응답 계약은 tting API 규약: 성공 봉투 없음, 목록 `{ items, nextCursor }`, 오류 `{ code, message, detail?, errors? }`, `X-Request-Id`, UTC ISO 8601.
- **좁은 포트 인터페이스**: tting-os 는 공개 레포이므로 비공개 레포의 OpenAPI 전체를 벤더링하지 않는다. 실제로 부르는 연산만 Rust 트레이트로 선언하고, 기록해 둔 응답 픽스처로 계약 시험을 한다. tting 쪽 경로가 바뀌면 계약 시험이 깨진다.

```rust
#[async_trait]
pub trait TtingMarket: Send + Sync {
    async fn home(&self, cursor: Option<&str>) -> AppResult<HomePage>;
    async fn search(&self, q: &SearchQuery) -> AppResult<Page<SkuCard>>;
    async fn sku(&self, sku_id: Uuid) -> AppResult<SkuDetail>;                 // 현재 회차 + 요구사항 + 판매 형태
    async fn snapshot(&self, sku_id: Uuid, revision: i32) -> AppResult<Snapshot>; // local_install=allowed 이고 권한 있을 때만 200
    async fn entitlements(&self) -> AppResult<Vec<Entitlement>>;              // 내가 받은 · 산 상품
    async fn record_install(&self, req: InstallRecord) -> AppResult<()>;      // 설치 수 · 새 버전 알림용
    async fn run(&self, req: CloudRunRequest) -> AppResult<CloudRun>;         // 1회 사용 · 바로 사용
    async fn run_status(&self, run_id: Uuid) -> AppResult<CloudRun>;
    async fn run_events(&self, run_id: Uuid) -> AppResult<EventStream>;      // SSE
}
```

실제 경로 이름은 tting-cloud 의 공개 마켓 API 가 정해지면 `tting/src/market/paths.rs` 한곳에 둔다(09 미결 M1).

### 3-2. 로그인

tting 계정 로그인은 **OAuth 2.1 Authorization Code + PKCE, 루프백 리디렉트**(RFC 8252)다. 클라이언트는 공개 클라이언트(시크릿 없음)다.

1. `tting.sign_in` → app-server 가 `state` · `code_verifier` 를 만들고 `http://127.0.0.1:<app_port>/oauth/callback` 을 redirect 로 인가 주소를 돌려준다.
2. 화면이 OS 기본 브라우저로 연다(`platform::open_url`).
3. 콜백에서 코드를 토큰으로 바꾸고 `tting/session` 키 저장소 항목에 넣는다. `config.yml` 에는 `tting.user` 표시 이름만 남긴다.
4. 토큰 갱신은 `tting` 모듈의 단일 갱신자만 한다(경계 ⑥). 갱신 실패 → `notice {key:'tting.session_expired'}` → 다시 로그인.
5. 클라이언트 ID 는 tting 이 tting-os 용으로 발급한 공개 ID 를 `apps/src/modules/tting/src/client.rs` 에 상수로 둔다. 비밀이 아니다. Settings → tting Account → 고급에서 바꿀 수 있다(스테이징 · 사내 설치형).

### 3-3. 캐시 · 오프라인

| 자료 | 저장 | 유효 | 오프라인 |
|---|---|---|---|
| 홈 · 검색 결과 | `market_cache` (키 = 질의 해시) | 10분 | 마지막 결과 + "오프라인" 띠 |
| 상품 상세 | `market_cache` | 1시간 | 마지막 결과, 설치 · 실행 버튼 비활성 |
| 아이콘 · 이미지 | `~/.tting-os/market/img/<sha256>` | 30일 | 사용 |
| 스냅샷 | 설치할 때만 받아 바로 로컬 정의로 바꾼다. 원본 스냅샷은 보관하지 않는다 | — | — |

## 4. 로컬 데이터 모델 (app DB, `market` 크레이트 소유, `06xx`)

```sql
CREATE TABLE market_cache (
  key          text PRIMARY KEY,           -- 'home:<cursor>' · 'search:<sha256>' · 'sku:<uuid>'
  body         jsonb NOT NULL,             -- tting 응답 원문 (비밀 없음)
  lang         text NOT NULL,              -- 받은 언어. 언어를 바꾸면 무효
  fetched_at   timestamptz NOT NULL,
  expires_at   timestamptz NOT NULL
);

CREATE TABLE market_installs (
  id                 uuid PRIMARY KEY,     -- UUIDv7
  sku_id             uuid NOT NULL,
  sku_kind           text NOT NULL CHECK (sku_kind IN ('AGENT','SKILL','WORKFLOW','BUNDLE')),
  revision           int  NOT NULL,
  name               text NOT NULL,        -- 받을 때 언어의 이름 사본
  mode               text NOT NULL CHECK (mode IN ('local','fork')),
  state              text NOT NULL CHECK (state IN ('pending','installed','failed','removed')),
  error_key          text,                 -- i18n 키
  latest_revision    int,                  -- 업데이트 확인 결과
  tting_install_id   uuid,                 -- record_install 응답
  installed_at       timestamptz,
  created_at         timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE market_install_resources (
  id               uuid PRIMARY KEY,
  install_id       uuid NOT NULL REFERENCES market_installs(id) ON DELETE CASCADE,
  requirement_key  text,                   -- NULL = 상품 본체
  resource_kind    text NOT NULL CHECK (resource_kind IN ('AGENT','SKILL','WORKFLOW','MCP_SERVER','KNOWLEDGE','PLUGIN')),
  local_ref        text,                   -- 로컬 리소스 참조 (agent:<id> · skill:<id> · account:<name> · vault:<name> · plugin:<id>)
  origin           text NOT NULL CHECK (origin IN ('PRIMARY','BUNDLED','PICKED','CREATED','UNRESOLVED'))
);

CREATE TABLE market_runs (
  id            uuid PRIMARY KEY,
  sku_id        uuid NOT NULL,
  tting_run_id  uuid NOT NULL UNIQUE,
  kind          text NOT NULL CHECK (kind IN ('once','direct','subscription')),
  state         text NOT NULL CHECK (state IN ('queued','running','succeeded','failed','canceled')),
  artifact_refs jsonb NOT NULL DEFAULT '[]', -- 로컬 Artifact 참조
  started_at    timestamptz, finished_at timestamptz,
  created_at    timestamptz NOT NULL DEFAULT now()
);
```

## 5. 로컬 설치 흐름

```mermaid
sequenceDiagram
  participant UI as Desktop
  participant M as market
  participant T as tting (api.tting.ai)
  participant A as accounts (05)
  participant P as plugins (04)
  participant L as app · runs · skills (로컬 정의)

  UI->>M: market.detail {sku_id}
  M->>T: sku(sku_id)
  T-->>M: SkuDetail (local_install, requirements[])
  M-->>UI: 요구사항 목록 (종류와 무관한 한 화면)
  UI->>M: market.install {mode:'local', resolutions[]}
  M->>T: snapshot(sku_id, revision)
  T-->>M: Snapshot
  M->>M: 사전 검사 (§5-1) — 실패하면 중단
  loop 요구사항마다
    alt PLUGIN
      M->>P: 설치돼 있나? 없으면 plugins.install (서명 검증)
    else MCP_SERVER
      M->>A: 이미 연결된 계정을 고르거나(PICKED) 주소로 새 연결(CREATED, OAuth)
    else KNOWLEDGE
      M->>L: 내 vault 를 고른다 (상품에 지식은 실려 오지 않는다)
    else AGENT · SKILL · WORKFLOW
      M->>M: bundled 면 함께 설치(BUNDLED), 아니면 로컬에서 고름(PICKED)
    end
  end
  M->>L: 스냅샷을 로컬 정의로 복제, requirement_key → 로컬 참조
  M->>L: 트리거는 꺼진 채로 만든다
  M->>T: record_install
  M-->>UI: install (state=installed) · changed {scope:'market'}
```

### 5-1. 사전 검사 (경계 ⑮)

스냅샷을 로컬에 쓰기 전에 모두 통과해야 한다. 하나라도 걸리면 `failed` + 이유 키.

1. **실행 코드 없음**: 스킬 파일 확장자 허용 목록(`.md .txt .json .yaml .yml .csv .png .jpg .svg .pdf`) 밖이면 거절. 실행 코드는 플러그인으로만 온다.
2. **비밀 없음**: 모든 텍스트에 §02-4-2 패턴 검사. MCP 요구사항의 `mcp_config_text` 는 URL · 이름만 남기고 헤더 · 토큰 필드를 버린다.
3. **크기**: 스킬 파일 합계 50MB, 파일 1,000개 이하.
4. **경로**: `..` · 절대 경로 · 심볼릭 링크 금지.
5. **스키마**: 워크플로 그래프는 순환 없음, task kind 는 tting-os 가 아는 것만(모르는 kind → 그 Task 비활성 + 안내).

### 5-2. 로컬 정의로 바꾸기

| 스냅샷 | tting-os 로컬 |
|---|---|
| Agent 스냅샷(system_prompt · model · approval_policy) | 역할(Role) 사용자 스킬 `roles/role-<slug>` + Work 영역 설정. `model: auto` 는 `models.run` |
| Skill 스냅샷 + 파일 | `~/.tting-os/skills/market/<sku_id>/` + 스킬 목록 등록 |
| Workflow 스냅샷(task · edge · trigger) | Universe 예약 작업(`jobs`) · Run 일정(`schedules`) · 할 일 묶음으로 옮긴다. PROMPT task → 프롬프트 작업, MCP task → 승인 카드 필수 도구 호출, CONDITION · TRANSFORM → 로컬 평가기, NOTIFY → `outputs`(외부 쓰기 관문) |
| Trigger | 항상 꺼진 상태로 만들고 "요구사항을 다 채우면 켜세요" 카드 |

## 6. 클라우드 실행 (1회 사용 · 바로 사용 · 결과 받아보기)

- `market.run { sku_id, inputs }` 는 **승인 카드**를 거친다(포인트가 나가는 동작). MCP 도구 `run_market_item` 도 같은 승인.
- 입력에 로컬 파일이 있으면 사용자가 고른 파일만 tting 파일 업로드로 올린다. vault 를 통째로 보내지 않는다.
- 결과 이벤트는 SSE 로 받아 Artifact 로 저장하고 Today 카드 · 알림을 띄운다.
- 구독 결과는 1시간마다 `market.subscriptions` 루프가 새 결과를 당겨 온다(푸시 채널은 로드맵).

## 7. 화면

| 화면 | 내용 |
|---|---|
| Marketplace 홈 | 섹션(오피셜 · 인기 · 새로 나온 · 업무별) 카드 목록. 카드: 아이콘 · 이름 · 한 줄 요약 · 종류 · 판매 형태 배지 · "tting official" 표기 |
| 검색 | 키워드 · 종류 · 분류 · 정렬, 커서 페이지 |
| 상세 | 설명(마크다운, 스크립트 제거 렌더) · 요구사항 목록 · 모델 · 승인 정책 · 판매 형태별 버튼(설치 · 실행 · 구독 · tting 에서 사기) |
| 설치 마법사 | 요구사항을 하나씩 채운다. 필수가 아니면 "나중에" 가능(UNRESOLVED) |
| 내 상품 | 설치본 · 클라우드 실행 기록 · 구독 · 새 버전 알림 · 삭제 |

상품 이름 · 설명은 tting 이 `Accept-Language` 로 내려 주는 언어를 쓰고, 해당 언어가 없으면 tting 이 정한 기본 언어로 보이며 "원문" 표시를 붙인다. 화면의 고정 문구는 06 의 7개 언어 키로.

## 8. 시험 시나리오

1. 로그인 안 한 상태: 홈 · 검색 · 상세는 보이고 설치 · 실행 버튼은 "로그인" 으로 바뀐다.
2. `local_install: denied` 상품의 `snapshot` 호출이 403 → 설치 버튼이 애초에 없다.
3. 스킬 파일에 `.sh` 가 섞인 스냅샷 → `failed`, `error_key = market.install.executable_file`.
4. MCP 요구사항 `mcp_config_text` 에 토큰 헤더 → 헤더를 버리고 설치, 연결은 OAuth 로 새로.
5. 설치 뒤 원본 회차 증가 → `check_updates` 가 알림, 자동 반영 없음.
6. 오프라인: 캐시로 홈이 뜨고 "오프라인" 띠, 설치 · 실행 비활성.
7. 언어 변경: 캐시 무효화 후 새 언어로 다시 받는다.
