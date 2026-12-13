# 00 — 개요 · 전체 아키텍처

> 이 문서 세트는 **tting-os** 를 처음부터 구현할 때 AI 에이전트나 개발자에게 그대로 넘길 수 있는 구현 수준 설계도(Implementation-Grade Blueprint)다.
> 기준은 Universe 설계 원문(9권)과 그것을 Rust · Tauri v2 로 옮긴 Universe 구현 계약이다. Universe 에서 그대로 가져오는 것은 "Universe 와 같음"으로 적고, **tting-os 에서 달라지는 것만 자세히 적는다.**
> 작성일 2026-12-13. 모든 일시는 ISO 8601 + 시간대, 모든 신규 식별자는 UUIDv7 이다.

## 1. tting-os 가 무엇인가

tting-os 는 내 컴퓨터(Windows · macOS · Linux)에 설치하는 **로컬-퍼스트 AI 업무 데스크톱 앱**이다. Universe 의 할 일 · 대화 · 맡긴 일(Run) · 기억 · 지식 그래프 · 플러그인 체계를 그대로 가지면서 세 가지가 더해진다.

| # | 더해지는 것 | 한 줄 정의 | 문서 |
|---|---|---|---|
| 1 | **Marketplace** | tting 서비스(`api.tting.ai`)에서 상품(Agent · Skill · Workflow · 묶음)을 받아 와서 보여 주고, 내 컴퓨터에 설치하거나 tting 에서 실행한다 | [03](./03-marketplace.md) |
| 2 | **Plugin** | tting-os 전용 플러그인을 GitHub `VMS-Holdings/tting-os-plugin` 의 **릴리스 자산**에서만 받는다. 마켓플레이스와 경로가 다르다 | [04](./04-plugins.md) |
| 3 | **크로스 플랫폼 · 7개 언어 · OAuth 우선** | Windows · macOS · Linux 를 같은 코드로 지원하고, 화면은 영어 · 일본어 · 중국어 · 한국어 · 스페인어 · 프랑스어 · 포르투갈어 7개를 기본 제공한다. 서드파티 MCP 는 가능한 한 OAuth 로 붙인다 | [05](./05-mcp-and-oauth.md) · [06](./06-i18n.md) · [07](./07-cross-platform.md) |

## 2. 설계서 목록

| # | 문서 | 범위 | 이 문서를 넘길 때 |
|---|---|---|---|
| 00 | 본 문서 | 철학 · 토폴로지 · Universe 대비 변경표 · 12+4 코드 강제 경계 · 구현 순서 | 처음 스캐폴딩 |
| 01 | [모노레포 · 모듈](./01-monorepo-and-modules.md) | 레포 레이아웃, 크레이트/패키지 계층, 소유권, RPC · MCP 목록 | 새 모듈 추가 |
| 02 | [설정 · 비밀값](./02-settings-and-secrets.md) | `~/.tting-os/`, `config.yml` 계약, OS 키 저장소, Settings 화면 11탭, "모든 설정은 Settings 에서" 규칙 | 설정 · 비밀 처리 구현 |
| 03 | [Marketplace](./03-marketplace.md) | tting 서비스 연동, 상품 모델, 판매 형태별 실행 경로, 설치 · 요구사항 해소, 캐시 · 오프라인 | 마켓 구현 |
| 04 | [Plugin](./04-plugins.md) | `tting-os-plugin` 레포 구조, 릴리스 · 서명 · 레지스트리, 매니페스트 v1, 프로세스 규약, CLI 심, 다국어 게이트 | 플러그인 런타임 · 플러그인 레포 구현 |
| 05 | [MCP · OAuth](./05-mcp-and-oauth.md) | 서드파티 MCP OAuth 2.1 흐름(CIMD · DCR · PKCE · Resource Indicator), 연결 유형 3종, 토큰 갱신 단일화 | 계정 연결 구현 |
| 06 | [다국어](./06-i18n.md) | 7개 언어 키 체계, 앱 · 서버 · 플러그인 공통 형식, 검사기, 번역 흐름 | 화면 · 문구 구현 |
| 07 | [크로스 플랫폼](./07-cross-platform.md) | OS 별 경로 · 프로세스 · 자동 시작 · DB · 셸 · 파일 권한 차이와 추상화 | 플랫폼 계층 구현 |
| 08 | [CI/CD · 릴리스](./08-ci-cd-and-release.md) | 3 OS CI 매트릭스, 앱 서명 · 업데이터, 플러그인 레포 워크플로, 비밀값 유출 차단 | 파이프라인 구현 |
| 09 | [로드맵 · 미결](./09-roadmap-and-open-questions.md) | 단계별 구현 순서, 완료 기준, 기획 결정이 필요한 항목 | 일정 · 기획 |

## 3. 핵심 철학 (Universe 5원칙 + tting-os 3원칙)

Universe 에서 그대로:

1. **로컬-퍼스트 단일 사용자** — 모든 HTTP/MCP 서버는 `127.0.0.1` 에만 묶는다.
2. **단일 소유권** — 확정 지식의 정본은 vault 파일, 그래프 DB 와 임베딩은 언제든 다시 만드는 파생 색인.
3. **코드로 강제하는 경계** — 외부 쓰기 · 읽기 전용 MCP · 승인 카드 · 비밀 가리기 · 로컬 요청 검사 · 반복 차단은 프롬프트가 아니라 코드와 테스트로 막는다.
4. **수집은 모델 없이, 보강은 도구 없이** — 외부 수집은 결정적 코드, 일괄 LLM 판정은 JSON 스키마만 돌려준다.
5. **앱 묶음과 사용자 셋업 분리** — 앱 번들은 기본값만, 사용자 설정 · 스킬 사본 · 설치 플러그인은 `~/.tting-os/` 하나에.

tting-os 에서 더하는 것:

6. **모든 설정은 Settings 화면에서** — 사용자가 바꿔야 하는 값 가운데 환경변수나 파일 손편집으로만 바꿀 수 있는 값은 없다. 환경변수는 개발용 덮어쓰기로만 쓴다([02](./02-settings-and-secrets.md) §5).
7. **비밀값은 레포 · 설정 파일 · 로그 어디에도 없다** — 비밀은 OS 키 저장소에만 둔다. 레포에는 예시 값조차 실제 형식의 비밀을 두지 않고, CI 가 매 푸시마다 스캔한다([02](./02-settings-and-secrets.md) §3, [08](./08-ci-cd-and-release.md) §4).
8. **출처가 둘이고 섞지 않는다** — 업무 상품(Agent · Skill · Workflow)은 tting 서비스에서, 실행 코드(플러그인)는 서명된 GitHub 릴리스에서만 온다. 마켓 상품이 플러그인을 필요로 하면 **요구사항**으로 가리킬 뿐 코드를 싣지 않는다.

## 4. 전체 토폴로지

```mermaid
flowchart TB
  subgraph Setup["사용자 셋업 ~/.tting-os/ (git 에 넣지 않음)"]
    CFG["config.yml — 비밀 아닌 설정 전부"]
    KS[("OS 키 저장소\nmacOS Keychain · Windows Credential Manager · Linux Secret Service")]
    SK["skills/ — 앱 · 플러그인 스킬 사용자 사본"]
    PLG["plugins/<id>/<ver>/ + state.json"]
    MKT["market/ — 상품 캐시 · 설치 기록"]
    DATA["data/ — 내장 Postgres · 플러그인 자료 · 로그"]
  end

  subgraph Local["로컬 프로세스 (127.0.0.1)"]
    DESK["Desktop (Tauri v2)\nServerWatchdog · 트레이 · 자동 시작"]
    APP["tting-os-app-server :7990\n/agent/* · /mcp · /mcp/work · /mcp/connect · /plugins/* · /oauth/callback"]
    MEM["tting-os-memory-server :7991\n읽기 전용 /mcp · 수집 · 보강"]
    PG[("내장 PostgreSQL 17 + pgvector\n:7992 · app · memory · kg")]
    PP["플러그인 프로세스들\n(stdio JSON-RPC)"]
    CLI["tting-os CLI\n(RPC 클라이언트 · 플러그인 MCP 심)"]
  end

  subgraph Remote["원격"]
    TS["tting 서비스\napi.tting.ai · OAuth"]
    GH["GitHub\nVMS-Holdings/tting-os-plugin Releases"]
    MCPX["서드파티 MCP 서버\n(Notion · Linear · Slack · GitHub · Google …)"]
    LLM["모델 제공자\n(Claude · Gemini · OpenAI · tting 게이트웨이)"]
  end

  DESK <-->|invoke → HTTP| APP
  APP <--> PG
  MEM <--> PG
  APP <-->|stdio| PP
  CLI <-->|HTTP| APP
  APP -->|Marketplace · 로그인| TS
  APP -->|registry.json · 자산 · 서명| GH
  APP <-->|OAuth 2.1 + Streamable HTTP| MCPX
  MEM -->|읽기 수집| MCPX
  APP --> LLM
  Setup -.-> APP
  Setup -.-> MEM
```

## 5. Universe 대비 변경표

| 영역 | Universe | tting-os | 이유 |
|---|---|---|---|
| 지원 OS | macOS arm64 | Windows x64 · macOS arm64/x64 · Linux x64/arm64 | 요구사항 |
| 사용자 셋업 폴더 | `~/.universe/` | `~/.tting-os/` (Windows 는 `%USERPROFILE%\.tting-os`) | 한 폴더 복사로 이주하는 원칙 유지 |
| 비밀값 | 키체인 `universe-<계정>` + `~/.universe/.env` | OS 키 저장소만. `.env` 없음 | Windows · Linux 에 키체인 · chmod 600 이 없다. 플러그인 비밀도 Settings 에서 입력 |
| DB | Docker `pgvector/pgvector:pg17` | 앱이 함께 싣는 내장 Postgres 17 + pgvector(기본) 또는 외부 Postgres | Windows · Linux 일반 사용자에게 Docker 를 요구하지 않는다 |
| 상주 프로세스 | launchd + Tauri ServerWatchdog | Tauri ServerWatchdog + OS 별 자동 시작(LaunchAgent · 레지스트리 Run · XDG autostart) | launchd 는 macOS 전용 |
| 플러그인 출처 | 같은 레포 `drakejin/universe` 릴리스 + 코드에 박은 REGISTRY | 별도 공개 레포 `VMS-Holdings/tting-os-plugin` 릴리스 + **서명된 `registry.json`** | 앱 릴리스 없이 플러그인 추가, 출처 위조 방지 |
| 플러그인 내려받기 | `gh` CLI + 키체인 GH_TOKEN | 앱이 GitHub REST 를 직접 호출(토큰 없음, 선택 토큰은 키 저장소) | `gh` 설치를 요구하지 않는다 |
| 플러그인 MCP 심 | `<data>/bin/<name>-mcp` bash 스크립트 | `tting-os plugin-mcp <id>` CLI 하위 명령 | bash 가 없는 Windows 에서도 같은 등록 명령 |
| 플러그인 비밀 | `~/.universe/.env` 경로 전달 | 매니페스트 `settings[].type: "secret"` → 키 저장소, 플러그인은 `host.secret` 으로 자기 키만 읽음 | 요구사항 6 · 7 |
| 계정 연결 | Linear · Notion 만 DCR, Slack 은 내 앱, GitHub 은 `gh` | 모든 서드파티 MCP 를 OAuth 로: CIMD → DCR → tting 공용 연결 → 내 앱 순서 | 요구사항 "가능한 모두 OAuth" |
| 화면 언어 | ko · en · ja | en · ja · zh-Hans · ko · es · fr · pt-BR (기준 en) | 요구사항 |
| Marketplace | 없음 | tting 서비스 연동 | 요구사항 |
| 모바일 원격(ngrok) | 있음 | 1단계에서 뺀다(로드맵 P4) | 공개 레포 · 다중 OS 에서 터널 기본 탑재는 위험 대비 이득이 작다 |
| 레퍼런스 플러그인 | `jin_voice` · `jin_stock` · `hello` 를 앱 레포에 | 앱 레포에는 `sdk` 와 시험용 `hello` 만. 실제 플러그인은 전부 플러그인 레포 | 출처 하나 |

## 6. 코드로 강제하는 경계 (Universe 12 + tting-os 4)

Universe 12개는 이름만 바꿔 그대로 둔다: ① 외부 쓰기 단일 관문(`outputs`) ② memory MCP 읽기 전용 ③ 로컬 요청 Host · Origin 검사 ④ 렌더러는 `invoke` 만 ⑤ 비밀 가리기(`scrub`) ⑥ OAuth refresh 는 한 프로세스만 ⑦ 일괄 모델 무도구 ⑧ 지식 원본 불변(`kg_read`/`kg_sync`) ⑨ 승인 카드 강제 ⑩ 비중단 업데이트 + 워치독 ⑪ `LoopGuard` 10회 반복 차단 · 세션별 advisory lock ⑫ 최소 PATH 보강(OS 별, [07](./07-cross-platform.md) §6).

tting-os 가 더한다:

| # | 경계 | 강제 방법 | 시험 |
|---|---|---|---|
| ⑬ | **비밀값은 키 저장소에만** | `tting-os-secrets` 크레이트만 비밀을 읽고 쓴다. `config.yml` 쓰기 경로는 값이 비밀 형식(토큰 · 키 패턴)이면 `Invalid` 로 거절한다 | `config/src/edit.rs` 시험이 알려진 키 패턴 20종을 넣어 모두 거절되는지 본다. 레포 전체 `gitleaks` CI |
| ⑭ | **플러그인 코드의 출처는 서명된 릴리스뿐** | `registry.json` 은 앱에 박은 ed25519 공개키로 서명을 검증한 것만 쓰고, 자산은 레지스트리에 적힌 SHA-256 과 맞아야 푼다. 임의 URL · 로컬 파일 설치는 개발 모드(`TTING_OS_PLUGIN_DEV`)에서만 | 서명 변조 · 해시 불일치 · 다른 레포 자산 시험 |
| ⑮ | **마켓 상품은 실행 코드 · 비밀을 싣지 않는다** | 설치기가 상품 스냅샷에서 실행 파일 · 스크립트 확장자, 비밀 패턴을 발견하면 설치를 거절한다. 상품의 MCP 요구사항은 주소 · 이름만 받고 자격증명은 설치자가 OAuth 로 새로 만든다 | 악성 스냅샷 픽스처 |
| ⑯ | **화면 문구는 7개 언어가 다 있어야 빌드된다** | 앱은 `i18n check` 가 실패하면 CI 가 실패한다. 플러그인은 게이트를 통과하지 못하면 릴리스 · 레지스트리에서 빠진다 | [06](./06-i18n.md) §5 |

## 7. 구현 순서 요약

자세한 단계와 완료 기준은 [09](./09-roadmap-and-open-questions.md).

1. 기반: 모노레포 · 플랫폼 계층 · 설정/비밀 · 내장 DB · i18n 골격 · 3 OS CI (00 · 01 · 02 · 06 · 07 · 08)
2. Universe 기능 이식: 할 일 · 대화 · Run · 기억 · vault · 지식 (Universe 설계 01 · 03 · 04 · 05 · 06 그대로)
3. 계정 연결: 서드파티 MCP OAuth (05)
4. 플러그인: 런타임 · 플러그인 레포 · 서명 레지스트리 · 다국어 게이트 (04)
5. Marketplace: tting 로그인 · 상품 목록 · 설치 · tting 실행 (03)
6. 배포: 3 OS 서명 · 자동 업데이트 (08)
