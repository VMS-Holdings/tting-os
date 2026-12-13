# 05 — 서드파티 MCP · OAuth

> 서드파티 MCP 서버(Notion · Linear · Slack · GitHub · Google · Atlassian · 사용자 지정 …)는 **가능한 모두 OAuth 로** 붙인다. API 키 · 개인 토큰을 붙여 넣는 방식은 OAuth 를 지원하지 않는 서버에만 남기는 마지막 수단이다.
> 기준은 MCP Authorization 명세(2025-11-25 및 그 뒤 개정)다: 보호 리소스 메타데이터(RFC 9728) → 인가 서버 메타데이터(RFC 8414) → 클라이언트 식별(CIMD 우선, DCR 은 하위 호환) → Authorization Code + PKCE → Resource Indicator(RFC 8707).

## 1. 연결 순서 — 무엇을 먼저 시도하나

`accounts.connect { provider }` 또는 `accounts.add_custom_mcp { url }` 이 부르는 `accounts::flow::begin()` 은 아래 순서로 **처음 되는 방식**을 쓴다. 사용자가 Settings 에서 방식을 직접 고르면 그 방식만 쓴다.

| 순서 | 방식 | 언제 되나 | 비밀이 생기나 |
|---|---|---|---|
| 1 | **사전 등록 공개 클라이언트** | tting-os 가 그 제공자에 공개 클라이언트(시크릿 없음)를 미리 등록해 둔 경우. 클라이언트 ID 는 `providers.rs` 상수 | 없음 |
| 2 | **CIMD** (Client ID Metadata Document) | 인가 서버 메타데이터에 `client_id_metadata_document_supported: true` | 없음. `client_id` 가 tting-os 메타데이터 문서 URL |
| 3 | **DCR** (RFC 7591) | 메타데이터에 `registration_endpoint` 가 있을 때. 공개 클라이언트로 등록하고 결과 `client_id` 를 `oauth_clients` 표에 캐시 | 없음(공개 클라이언트로만 등록) |
| 4 | **tting 공용 연결** | 위가 모두 안 되고, tting 서비스가 그 제공자의 공용 OAuth 앱을 운영할 때 (Slack · Google 등) | tting 이 시크릿을 갖는다. tting-os 는 갖지 않는다 |
| 5 | **Device Authorization Grant** (RFC 8628) | 제공자가 device flow 를 지원하는 공개 클라이언트일 때 (예: GitHub OAuth App) | 없음 |
| 6 | **내 앱** | 사용자가 그 제공자에 직접 OAuth 앱을 만들고 Settings 에 클라이언트 ID (+필요하면 시크릿)를 넣을 때 | 시크릿은 키 저장소 `oauth_clients/<provider>/secret` |
| 7 | API 키 · 토큰 | OAuth 를 아예 지원하지 않는 서버. Settings 에 "OAuth 미지원" 경고와 함께 | 키 저장소 `accounts/<계정>/token` |

tting 정책의 연결 유형 3종(공용 · 개별 · custom)과의 대응: **공용** = 4, **개별** = 1 · 2 · 3 · 5 · 6, **custom** = `accounts.add_custom_mcp` 로 주소만 넣고 1~7 을 자동 판정.

## 2. 비밀을 tting-os 가 갖지 않는 이유와 방법

- tting-os 는 사용자 컴퓨터에서 도는 **공개 클라이언트**다. 바이너리에 넣은 클라이언트 시크릿은 누구나 꺼낼 수 있으므로 비밀이 아니다. 그래서 tting-os 레포 · 바이너리에는 **어떤 클라이언트 시크릿도 넣지 않는다**(요구사항 "credential 은 어느 것도 공개되면 안 된다").
- 시크릿이 필요한 제공자는 (a) tting 서비스가 서버에서 시크릿을 들고 대신 교환하는 **공용 연결**, 또는 (b) 사용자가 자기 앱 시크릿을 키 저장소에 넣는 **내 앱** 둘 중 하나로만 붙는다.
- 공용 연결은 토큰이 tting 서버를 한 번 거친다. 사내 정책상 그것도 안 되는 사용자를 위해 Settings → Connections → "tting 공용 연결 쓰지 않기" 스위치를 둔다(끄면 순서 4 를 건너뛴다).

## 3. 흐름

```mermaid
sequenceDiagram
  participant UI as Desktop
  participant A as accounts (app-server)
  participant M as MCP 서버
  participant AS as 인가 서버
  participant B as 브라우저
  participant K as 키 저장소

  UI->>A: accounts.connect {provider}
  A->>M: POST /mcp (토큰 없이)
  M-->>A: 401 WWW-Authenticate: Bearer resource_metadata="…"
  A->>M: GET /.well-known/oauth-protected-resource (RFC 9728)
  A->>AS: GET /.well-known/oauth-authorization-server · openid-configuration (RFC 8414)
  alt 사전 등록
    A->>A: providers.rs 클라이언트 ID
  else CIMD 지원
    A->>A: client_id = https://os.tting.ai/oauth/client.json
  else DCR 지원
    A->>AS: POST registration_endpoint (token_endpoint_auth_method=none, redirect_uris=[루프백])
  end
  A-->>UI: { url } (PKCE S256 · state · resource=<MCP URL> · scope)
  UI->>B: 기본 브라우저로 열기
  B->>AS: 로그인 · 동의
  AS-->>B: 302 http://127.0.0.1:<port>/oauth/callback?code&state
  B->>A: GET /oauth/callback
  A->>AS: POST token (code · code_verifier · resource)
  AS-->>A: access_token · refresh_token · expires_in
  A->>K: accounts/<계정>/oauth 저장
  A->>M: tools/list → 사람 확인 도구로 identity
  A-->>UI: changed {scope:'accounts'} · notice {key:'accounts.connected'}
```

세부 규칙:

1. **리디렉트 URI** 는 루프백 `http://127.0.0.1:<app_port>/oauth/callback` 이다(RFC 8252 §7.3). `localhost` 이름이 아니라 IP 리터럴을 쓴다. 포트를 바꾸면 DCR 캐시를 지우고 다시 등록한다. 루프백 포트를 정확히 맞춰야 하는 인가 서버를 위해 콜백은 앱 포트 하나로 고정한다.
2. **CIMD 문서** `https://os.tting.ai/oauth/client.json` 은 tting 이 정적 호스팅하는 공개 JSON 이다: `client_id`(=그 URL) · `client_name` · `redirect_uris: ["http://127.0.0.1/oauth/callback"]`(루프백은 포트 무관 매칭) · `grant_types: ["authorization_code","refresh_token"]` · `token_endpoint_auth_method: "none"`. 이 파일도 비밀이 없다. 문서 원본은 이 레포 `apps/oauth/client.json` 에 두고 배포 파이프라인이 올린다.
3. **PKCE S256 필수**, `state` 15분 유효, 콜백은 `state` 하나당 한 번만.
4. **Resource Indicator**: 인가 · 토큰 요청에 `resource=<MCP 서버 정규 URL>` 을 붙인다. 다른 서버로 토큰을 보내지 않는다(토큰 대상 검사: 저장된 `resource` 와 호출 대상 URL 이 같아야 `Authorization` 헤더를 붙인다).
5. **최소 스코프**: 보호 리소스 메타데이터의 `scopes_supported` 와 제공자 정의의 `scopes` 중 수집 · 사용에 필요한 것만. 쓰기 스코프는 사용자가 그 계정의 "쓰기 허용"을 켤 때 **추가 동의(incremental consent)** 로 받는다. 401 `insufficient_scope` 에 `scope=` 가 오면 그 스코프로 다시 인가한다.
6. **identity**: Universe 와 같이 `tools/list` 의 사람 확인 도구(`whoami` · `get_user` · `get-self` …)로 계정 이름 · 명부 연결을 정한다. 같은 사람을 다시 연결하면 그 계정 토큰만 바꾼다.

## 4. 토큰 저장 · 갱신

- 저장: 키 저장소 `accounts/<계정>/oauth` = `{ access_token, refresh_token?, expires_at, token_endpoint, client_id, resource, scope, method }` JSON. `config.yml` 의 계정 항목에는 `{ source, provider, method, mcp_url, vault, identity }` 만.
- **단일 갱신자**(경계 ⑥): 갱신은 app-server 의 `accounts::refresher` 한 곳만 한다. memory-server 수집기 · 플러그인 · CLI 는 app-server 에 `accounts.access_token { account }` 내부 RPC 로 받아 간다. app-server 가 꺼져 있으면 CLI 는 키 저장소를 읽되 **갱신하지 않고** 만료면 실패한다(refresh token 회전 충돌 방지).
- 갱신은 만료 5분 전. 실패가 `invalid_grant` 면 계정을 `needs_reauth` 로 두고 알림, 그 외 오류는 지수 백오프.
- 계정 삭제: 키 저장소 항목 · `oauth_clients` 캐시(그 계정만 쓰던 것) 삭제 + 인가 서버에 `revocation_endpoint` 가 있으면 토큰 폐기 요청.

## 5. 제공자 정의 (`accounts/src/providers.rs`)

```rust
pub struct Provider {
    pub id: &'static str,                 // "notion"
    pub name_key: &'static str,           // i18n 키
    pub mcp_url: &'static str,            // Streamable HTTP
    pub source: Option<&'static str>,     // 수집 소스 (없으면 도구 전용)
    pub preregistered_client_id: Option<&'static str>, // 공개 클라이언트 ID (비밀 아님)
    pub device_flow: Option<DeviceFlow>,  // RFC 8628 지원 시
    pub tting_shared: bool,               // tting 공용 연결 제공 여부 (서버가 /v1/oauth/providers 로 알려 준 값으로 덮어씀)
    pub read_scopes: &'static [&'static str],
    pub write_scopes: &'static [&'static str],
    pub identity_tools: &'static [(&'static str, &'static str)],
}
```

1단계 목록과 예상 방식(실측 후 고친다, 09 미결 C1):

| 제공자 | MCP | 예상 방식 | 수집 소스 |
|---|---|---|---|
| Notion | 원격 MCP | CIMD 또는 DCR | notion |
| Linear | 원격 MCP | CIMD 또는 DCR | linear |
| Atlassian (Jira · Confluence) | 원격 MCP | CIMD 또는 DCR | jira |
| GitHub | 원격 MCP | 사전 등록 공개 클라이언트 + device flow | github |
| Slack | 원격 MCP | tting 공용 연결 → 내 앱 | slack |
| Google (Calendar · Gmail · Drive) | 원격 MCP | tting 공용 연결 → 내 앱 | calendar · mail · drive |
| 사용자 지정 | 아무 원격 MCP | 자동 판정 1~7 | 없음 (도구만) |

Universe 가 쓰던 `gh` 로그인 · CalDAV 비밀번호 방식은 tting-os 에서 기본 경로가 아니다. CalDAV 는 OAuth 가 없으므로 순서 7 로만 남긴다.

## 6. 로컬(stdio) MCP

서드파티 MCP 가 로컬 실행 파일인 경우(사용자가 등록한 stdio 서버)는 OAuth 대상이 아니다. 규칙:

- 사용자가 Settings → Connections → "로컬 MCP 추가"로 명령 · 인자를 넣을 때 **실행 전 명시적 동의** 화면(명령 전체 표시)을 거친다.
- 환경변수로 비밀을 넘겨야 하면 값은 키 저장소에 넣고, 실행할 때만 자식 프로세스 환경에 주입한다. 설정 파일에는 `env_secret_refs: { NAME: "accounts/<계정>/env/NAME" }` 만.
- 플러그인 MCP 는 04 §8 의 CLI 심.

## 7. MCP 클라이언트 연결 (tting-os 를 밖에서 부를 때)

`/mcp/connect` 는 127.0.0.1 전용이라 OAuth 가 없다(Universe 와 같음). 다른 기기에서 부르는 원격 입구는 로드맵 P4 이고, 그때 tting-os 자신이 OAuth 2.1 보호 리소스가 되어 tting 계정으로 인가한다.

## 8. 시험 시나리오

1. 401 에 `WWW-Authenticate` 가 없는 서버 → `/.well-known/oauth-protected-resource` 를 MCP URL 기준으로 직접 시도, 그래도 없으면 순서 6 · 7 안내.
2. CIMD 지원 인가 서버 → 등록 요청 없이 인가 주소가 만들어진다.
3. DCR 응답에 `client_secret` 이 들어 있으면 버리고(공개 클라이언트로 다시 등록 시도), 저장하지 않는다.
4. `state` 재사용 · 만료 → 400, 토큰 교환 안 함.
5. 토큰의 `resource` 와 다른 MCP URL 로 호출 시도 → 헤더를 붙이지 않고 `Forbidden`.
6. 갱신 중 memory-server 가 같은 계정 토큰 요청 → 갱신이 끝날 때까지 기다렸다가 새 토큰을 받는다(갱신 한 번).
7. "tting 공용 연결 쓰지 않기" 켬 → Slack 연결이 내 앱 등록 화면으로 바로 간다.
