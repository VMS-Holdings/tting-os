# 02 — 설정 · 비밀값

> 두 가지 요구사항을 코드로 지키는 설계다.
> ① **credential 은 어느 것도 공개되면 안 된다** — 레포 · 설정 파일 · 로그 · 응답 · 이벤트 · 내보내기 · 마켓 상품 어디에도.
> ② **설정은 모두 Settings 화면에서 셋업할 수 있어야 한다** — 손으로 파일을 고치거나 환경변수를 잡아야만 되는 설정은 없다.

## 1. 사용자 셋업 폴더 `~/.tting-os/`

| OS | 기본 위치 | 바꾸는 방법 |
|---|---|---|
| macOS · Linux | `~/.tting-os/` | Settings → Advanced → 데이터 폴더 (옮기기 마법사) |
| Windows | `%USERPROFILE%\.tting-os\` | 같음 |

`TTING_OS_HOME` 환경변수는 개발 · 시험 전용 덮어쓰기다. 화면에는 "개발 모드" 띠가 뜬다.

```text
~/.tting-os/
├── config.yml              # 비밀 아닌 설정 전부 (§2). 주석 · 순서 보존 편집
├── skills/                 # 앱 · 플러그인 스킬 사용자 사본 (+ .tting-os-hashes)
├── plugins/<id>/<ver>/     # 설치 번들 (버전별 불변)
├── plugins/state.json
├── market/                 # 상품 캐시 이미지 · 설치 기록 사본
├── data/
│   ├── pg/                 # 내장 Postgres 데이터 디렉터리
│   ├── plugins/<id>/       # 플러그인 영속 자료 (버전과 무관)
│   ├── vectors/ · runtime/ # 0원 복원 스냅샷 (Universe 와 같음)
│   └── secrets.fallback    # 키 저장소가 없을 때만 (§3-3)
└── logs/                   # 앱 · 서버 · 플러그인 로그 (scrub 거친 것만)
```

새 컴퓨터로 옮길 때는 이 폴더를 복사하고, **비밀은 다시 입력한다**. 키 저장소 항목은 OS 밖으로 옮기지 않는다. 첫 실행 마법사가 "다시 입력할 항목" 목록을 보여 준다(`settings.export` 가 만든 `secrets-required.json`).

## 2. `config.yml` 계약

Universe `config.yml` 과 같은 모양에 tting-os 섹션을 더한다. **비밀 값을 넣을 수 있는 키는 하나도 없다.** 비밀이 필요한 자리는 `*_secret_ref` 로 키 저장소 항목 이름만 가리킨다(대개 자동으로 채워진다).

```yaml
# ~/.tting-os/config.yml — Settings 화면이 고친다. 손으로 고쳐도 되지만 같은 일을 화면에서 다 할 수 있다.
language: en                    # en | ja | zh-Hans | ko | es | fr | pt-BR
theme: system                   # system | light | dark

tting:                          # 03
  api_url: https://api.tting.ai
  # 인가 서버는 api_url 의 /.well-known/oauth-authorization-server 로 찾는다 (고급 설정에서 덮을 수 있음)
  region: auto
  cloud_runs: true              # 1회 사용 · 바로 사용 상품을 tting 에서 실행해도 되는가

market:
  show_cloud_only: true         # 내 컴퓨터에 설치할 수 없는 상품도 목록에 보일지
  auto_check_updates: true

plugins:                        # 04
  repo: VMS-Holdings/tting-os-plugin
  channel: stable               # stable | beta
  auto_update: true
  # github_token_secret_ref: plugins/github_token   # 선택. 비공개 포크를 쓸 때만

accounts: {}                    # 05. 계정마다 { source, provider, method, vault, mcp_url, token_ref }
people: [{ handle: me, name: Me, me: true }]

models:                         # Universe 와 같음. 제공자 API 키는 키 저장소
  conversation: claude-opus-5-5
  run: ""
  judge: claude-sonnet-5-5
  batch: claude-haiku-5-5
providers:
  anthropic: { mode: api_key }  # api_key | cli_login | tting_gateway
  google:    { mode: off }
  openai:    { mode: off }

db:
  mode: embedded                # embedded | external
  port: 7992                    # embedded 일 때 127.0.0.1 포트
  # external: { host: 127.0.0.1, port: 5432, user: tting_os, database_prefix: tting_os }  # 비밀번호는 키 저장소 db/password

ports: { app: 7990, memory: 7991 }
autostart: true                 # 로그인할 때 서버 띄우기 (07 §4)
telemetry: { crash_reports: false, usage: false }

vaults:
  work: { title: Work, default: true }
kg: { backend: postgres }
outputs: { enabled: false }
```

규칙:

- 편집은 `edit_config_file(paths, revision, ops)` 하나뿐이다. 바뀐 줄만 고치고 주석 · 키 순서를 보존한다. `revision` 이 다르면 `Conflict`.
- **비밀 모양 값 거절**: 어떤 키든 값이 알려진 비밀 패턴(§4-2)에 걸리면 `Invalid("secret_in_config")` 로 막고, 화면은 "이 값은 비밀로 보여요. 비밀 칸에 넣어 주세요"를 띄운다.
- 모르는 키는 지우지 않는다(상위 버전 · 플러그인 섹션 보존).
- 플러그인 섹션은 `plugins.<id>:` 아래에만 쓴다(Universe 의 `<manifest.config>` 최상위 섹션을 묶는다. 이름 충돌 방지).

## 3. 비밀값 — OS 키 저장소

### 3-1. 저장소

`tting-os-secrets` 가 `keyring` 크레이트 위에 얇게 선다.

| OS | 저장소 | service | account |
|---|---|---|---|
| macOS | Keychain (login) | `ai.tting.os` | `<SecretKey>` |
| Windows | Credential Manager (Generic) | `ai.tting.os:<SecretKey>` | 사용자 이름 |
| Linux | Secret Service (GNOME Keyring · KWallet) | `ai.tting.os` | `<SecretKey>` |

`SecretKey` 이름 규칙 — 소문자 · `/` 구분, 값의 종류를 이름으로 안다:

| 키 | 무엇 |
|---|---|
| `tting/session` | tting 로그인 토큰 묶음(JSON: access · refresh · expires_at · token_endpoint) |
| `providers/anthropic/api_key` · `providers/google/api_key` · `providers/openai/api_key` | 모델 제공자 키 |
| `accounts/<계정>/oauth` | 서드파티 MCP 토큰 묶음 |
| `oauth_clients/<provider>/secret` | "내 앱" 방식일 때만. 공개 클라이언트면 없음 |
| `plugins/<id>/<key>` | 플러그인 비밀 설정 |
| `plugins/github_token` | 선택 |
| `db/password` | 외부 Postgres 일 때만. 내장은 기동마다 무작위 생성해 메모리에만 |

### 3-2. 다루는 규칙

1. 비밀은 `SecretString` 타입으로만 들고 다닌다. `Debug` 는 `***`, `Serialize` 미구현.
2. RPC 응답 · 이벤트 · 로그 · 트레이스 · 오류 메시지 · 크래시 리포트에 값이 나가지 않는다. `settings.get` 은 `{ key, set: true }` 만.
3. 렌더러는 비밀을 **쓰기만** 한다(`settings.set_secret`). 읽어 오는 RPC 는 없다. 입력 칸은 `type=password`, 저장 후 비운다.
4. 플러그인은 자기 매니페스트에 선언한 `secret` 키만 `host.secret { key }` 역요청으로 읽는다. 호스트는 `plugins/<id>/` 접두사 밖을 거절한다. 환경변수로 넘기지 않는다(자식 프로세스 · 크래시 덤프 유출 방지).
5. 외부 원문 · Run 로그 · 트랜스크립트는 저장 · 표시 전에 `scrub` 를 거친다(Universe 와 같음). `scrub` 패턴에 키 저장소에 든 **실제 값들**도 동적으로 더한다 — 패턴에 안 걸리는 사설 토큰도 가린다.

### 3-3. 키 저장소가 없을 때

헤드리스 Linux · 일부 최소 데스크톱에는 Secret Service 가 없다. 이때:

1. `doctor` 가 경고를 띄우고 설치 안내(gnome-keyring · KeePassXC Secret Service)를 보여 준다.
2. 사용자가 Settings 에서 **"암호로 잠근 파일 저장소"** 를 고르면 `data/secrets.fallback` 에 저장한다. 형식: age(scrypt 수동 암호) 로 감싼 JSON. 파일 권한 0600. 앱을 켤 때 암호를 묻고 메모리에만 둔다.
3. 암호 없는 평문 파일 저장은 만들지 않는다.

## 4. 레포에 비밀이 들어가지 않게

### 4-1. 레포 규칙

- `config.example.yml` · 시험 픽스처 · 문서 예시에는 비밀 모양 값을 쓰지 않는다. 자리 표시는 `<set in Settings>` 로만.
- `.gitignore` 가 `config.yml` · `.env*` · `*.pem` · `*.p12` · `*.key` · `secrets.*` · `data/` 를 막는다.
- OAuth **클라이언트 ID** 는 비밀이 아니다(공개 클라이언트 · PKCE). 레포에 넣어도 된다. **클라이언트 시크릿**은 레포에 넣지 않는다 — tting-os 는 시크릿이 필요한 기밀 클라이언트를 직접 갖지 않는다(05 §2).
- 앱 서명 인증서 · 업데이터 서명 키 · 플러그인 레지스트리 서명 키는 GitHub Actions encrypted secrets(환경 보호 규칙 걸린 `release` 환경)에만. 공개키만 레포에 둔다(08 §3).

### 4-2. 막는 장치

| 어디서 | 무엇이 | 무엇을 |
|---|---|---|
| 개발자 PC | `scripts/hooks/pre-commit` (gitleaks protect --staged) | 스테이징한 변경 |
| PR · push | `.github/workflows/secret-scan.yml` | 전체 이력 (`gitleaks detect`) |
| 런타임 | `config::edit` 거절 · `scrub` | 설정 파일 · 로그 |
| 마켓 설치 | `market::install` 사전 검사 | 상품 스냅샷 (03 §5) |
| 플러그인 릴리스 | 플러그인 레포 CI | 플러그인 소스 · 묶음 (04 §7) |

알려진 패턴: 클라우드 키(AWS · GCP · Azure), 모델 제공자 키(`sk-ant-` · `sk-` · `AIza`), GitHub(`ghp_` · `gho_` · `github_pat_`), Slack(`xox[abprs]-`), Notion(`secret_` · `ntn_`), Linear(`lin_api_`), JWT, 개인키 PEM, `client_secret=` 대입, URL 의 `user:pass@`. 목록 정본은 `.gitleaks.toml` 이고 런타임 `scrub` 가 같은 파일에서 패턴을 만든다(하나의 출처).

## 5. "모든 설정은 Settings 에서"

### 5-1. Settings 탭

| 탭 | 다루는 것 | config.yml 키 | 키 저장소 |
|---|---|---|---|
| General | 언어 · 테마 · 자동 시작 · 데이터 폴더 · 단축키 | `language` `theme` `autostart` | — |
| tting Account | 로그인 · 워크스페이스 · API 주소(고급) | `tting.*` | `tting/session` |
| Marketplace | 클라우드 실행 허용 · 클라우드 전용 표시 · 업데이트 확인 | `market.*` | — |
| Plugins | 목록 · 설치 · 업데이트 · 플러그인별 설정 · 비밀 · MCP 등록 명령 · 레포 · 채널 | `plugins.*` | `plugins/*` |
| Connections | 서드파티 MCP 계정 · 사용자 지정 MCP · 내 앱 등록 | `accounts.*` | `accounts/*` · `oauth_clients/*` |
| Models | 제공자 모드 · API 키 · 시스템 모델 4역할 · 대화 모델 목록 | `models.*` `providers.*` | `providers/*` |
| Work | 영역별 모델 · 강도 · 승인/금지 도구 · 역할 | `work.*` `roles.*` | — |
| Vaults | vault 목록 · 기본 · 보관 기간 · 원격 저장소 | `vaults.*` | 원격 저장소 자격 |
| Batch | 시스템 배치 주기 · 평일만 | `loops.*` | — |
| Privacy | 크래시 리포트 · 사용 통계 · 로그 보관 | `telemetry.*` | — |
| Advanced | 포트 · DB 모드 · 외부 Postgres · 원본 config.yml 편집기(리비전 검사) · 내보내기/가져오기 · 개발 모드 표시 | `ports` `db` | `db/password` |

### 5-2. 규칙

1. 새 설정 키를 더하는 PR 은 **같은 PR 에서** Settings 화면 컨트롤 · 7개 언어 문구 · `settings` 시험을 함께 더한다. `scripts/check-settings.ts` 가 `config` 크레이트의 스키마(`schemars`) 에 있는 모든 경로가 화면 정의(`settings-schema.ts`) 에 있는지 비교한다. 빠지면 CI 실패.
2. 환경변수는 `TTING_OS_*` 개발용 덮어쓰기만 있다(`TTING_OS_HOME` · `TTING_OS_PLUGIN_DEV` · `TTING_OS_LOG`). 이 목록 밖의 환경변수는 읽지 않는다. 읽는 곳은 `config::env_overrides()` 하나.
3. 플러그인 설정도 같은 규칙: 매니페스트 `settings[]` 로 선언한 것만 존재하고 화면이 자동으로 그린다. 플러그인이 "이 파일을 고치세요"라고 안내하는 것은 플러그인 레포 리뷰 기준 위반이다.
4. 서버 재시작이 필요한 설정(포트 · DB 모드 · 데이터 폴더)은 저장할 때 `{ restart_required: true }` 를 돌려주고 화면이 "지금 다시 시작" 버튼을 띄운다. 워치독이 재시작한다.
