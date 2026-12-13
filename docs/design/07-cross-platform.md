# 07 — 크로스 플랫폼 (Windows · macOS · Linux)

> 세 OS 를 **같은 코드 · 같은 기능**으로 지원한다. OS 차이는 `tting-os-platform` 크레이트 하나에 가두고, 나머지 코드는 OS 를 모른다(01 §7 규칙 1).

## 1. 지원 대상

| OS | 최소 버전 | 아키텍처 | 묶음 |
|---|---|---|---|
| Windows | 10 22H2 · 11 | x64 (arm64 는 P3) | NSIS `.exe` 설치기 + `.msi` (사내 배포용) |
| macOS | 13 Ventura | arm64 · x64 | `.dmg` (universal 아님, 아키텍처별) |
| Linux | Ubuntu 22.04 · Debian 12 · Fedora 40 기준 glibc 2.35 | x64 · arm64 | `.AppImage` · `.deb` · `.rpm` |

UI 는 Tauri v2 시스템 웹뷰(WebView2 · WKWebView · WebKitGTK 4.1)다. WebView2 가 없는 Windows 는 설치기가 Evergreen 부트스트래퍼로 설치한다.

## 2. `platform` 크레이트 계약

```rust
pub struct Paths {
    pub home: PathBuf,        // ~/.tting-os  |  %USERPROFILE%\.tting-os
    pub config: PathBuf,      // home/config.yml
    pub data: PathBuf,        // home/data
    pub logs: PathBuf,        // home/logs
    pub plugins: PathBuf,     // home/plugins
    pub skills: PathBuf,      // home/skills
    pub runtime: PathBuf,     // 소켓 · 잠금 파일: $XDG_RUNTIME_DIR/tting-os | %LOCALAPPDATA%\tting-os\run | ~/Library/Caches/ai.tting.os/run
    pub app_bundle: PathBuf,  // 설치된 앱 자원 (skills 원본 · locales · migrations · 사이드카)
}

pub fn paths() -> AppResult<Paths>;
pub fn system_locale() -> Option<String>;
pub fn open_url(url: &Url) -> AppResult<()>;                 // http(s) 만
pub fn reveal_in_file_manager(p: &Path) -> AppResult<()>;
pub fn set_private_permissions(p: &Path) -> AppResult<()>;   // Unix 0600/0700 · Windows 현재 사용자만 ACL
pub fn user_path(existing: Option<&OsStr>) -> OsString;      // §6
pub fn kill_tree(pid: u32, grace: Duration) -> AppResult<()>;// Unix 프로세스 그룹 · Windows Job Object
pub fn spawn_options() -> SpawnOptions;                       // Windows: CREATE_NO_WINDOW · Job 등록 / Unix: setsid
pub mod autostart { pub fn enable() -> AppResult<()>; pub fn disable() -> AppResult<()>; pub fn is_enabled() -> bool; }
pub fn default_shell() -> Shell;                              // 사용자 터미널 안내용. 앱 내부 실행은 셸을 쓰지 않는다
```

## 3. OS 별 차이표

| 항목 | macOS | Windows | Linux | 원칙 |
|---|---|---|---|---|
| 셋업 폴더 | `~/.tting-os` | `%USERPROFILE%\.tting-os` | `~/.tting-os` | 한 폴더 이주 |
| 비밀 | Keychain | Credential Manager | Secret Service (없으면 잠근 파일) | 02 §3 |
| 상주 감시 | Tauri ServerWatchdog | 같음 | 같음 | 앱이 켜져 있는 동안 |
| 로그인 시 시작 | LaunchAgent `ai.tting.os.plist` | `HKCU\…\Run` 값 | `~/.config/autostart/ai.tting.os.desktop` | `tauri-plugin-autostart` |
| 트레이 | 메뉴바 아이콘 | 알림 영역 | StatusNotifierItem (없는 데스크톱은 숨김, 창만) | |
| 알림 | UNUserNotification | Toast (AUMID 등록) | libnotify | `tauri-plugin-notification` |
| 전역 단축키 | ⌥Space | Alt+Space 는 시스템 메뉴와 겹쳐 기본 Ctrl+Alt+Space | Ctrl+Alt+Space (Wayland 는 포털 지원 시만) | Settings → General |
| 커스텀 URL 스킴 | `tting-os://` (Info.plist) | 레지스트리 `HKCU\Software\Classes` | `.desktop` `x-scheme-handler` | 딥링크(마켓 상품 열기) |
| 경로 구분 · 대소문자 | `/` · 대소문자 무시(기본 APFS) | `\` · 무시 · 260자 제한 | `/` · 구분 | 경로 비교는 `platform::same_path`, Windows 는 `\\?\` 긴 경로 |
| 파일 잠금 | flock | 공유 모드 · 열린 파일 삭제 불가 | flock | 플러그인 버전 교체는 "새 폴더 → 포인터 바꾸기", 옛 폴더는 다음 기동 때 지움 |
| 줄바꿈 | LF | CRLF | LF | 우리가 쓰는 파일은 LF 고정(`.gitattributes` `* text=auto eol=lf`) |
| 실행 파일 | 서명 · 공증 필요 | 서명(SmartScreen) | 실행 비트 | 08 §3 |
| git · CLI 도구 | Homebrew 경로 | `%ProgramFiles%\Git\cmd` 등 | `/usr/bin` | §6 |

## 4. 프로세스 · 상주 모델

Universe 의 결론(launchd 대신 Tauri 메인이 서버를 자식으로 띄우고 감시)을 세 OS 공통으로 쓴다.

```mermaid
flowchart LR
  OSL["OS 로그인"] -->|autostart --minimized| DESK["Desktop (Tauri 메인)"]
  DESK -->|spawn + Job/그룹| PG["postgres 사이드카"]
  DESK -->|spawn| APP["app-server"]
  DESK -->|spawn| MEM["memory-server"]
  APP -->|spawn| PLG["플러그인 프로세스들"]
  DESK -. "10초마다 health (3초 제한)\n2회 실패 → 재기동, 15초 쿨다운" .-> APP
```

- 창을 닫아도 트레이에 남아 서버가 돈다. "종료"를 누르면 플러그인 `dispose`(30초) → 서버 → DB 순서로 내린다.
- 개발 중 서버가 이미 떠 있으면(같은 포트 health 가 tting-os 응답) 건드리지 않는다.
- 자식 프로세스는 Windows 에서 Job Object(`KILL_ON_JOB_CLOSE`), Unix 에서 프로세스 그룹으로 묶어 데스크톱이 죽으면 함께 정리된다.
- 앱이 꺼진 동안 배치(수집 · 예약 작업)는 돌지 않는다. 다음 기동 때 Universe 의 "정해진 때부터 5분 안에 못 돌면 건너뜀" 규칙대로 처리하고, Today 에 "놓친 일정" 카드.

## 5. CLI 설치

`tting-os` CLI 는 앱 번들 안에 있고, 첫 실행 마법사(또는 Settings → Advanced → "명령줄 도구 설치")가 PATH 에 넣는다.

| OS | 방법 |
|---|---|
| macOS | `/usr/local/bin/tting-os` 심볼릭 링크(관리자 권한 요청) 또는 `~/.local/bin` (권한 없이) |
| Windows | 설치기가 `%LOCALAPPDATA%\Programs\tting-os\bin` 을 사용자 PATH 에 추가 |
| Linux | `.deb` · `.rpm` 은 `/usr/bin/tting-os`, AppImage 는 `~/.local/bin/tting-os` 링크 |

플러그인 MCP 등록 명령(04 §8)이 이 CLI 에 기대므로 `doctor` 가 PATH 에서 찾히는지 확인한다.

## 6. PATH 보강 (경계 ⑫ 일반화)

GUI 로 띄운 앱은 사용자 셸의 PATH 를 못 받는다. `platform::user_path()` 가 OS 별 흔한 위치를 **뒤에** 붙인다(앞에 붙여 시스템 도구를 가리지 않는다).

- macOS: `~/.local/bin` · `/opt/homebrew/bin` · `/usr/local/bin`
- Linux: `~/.local/bin` · `/usr/local/bin` · `/snap/bin`
- Windows: `%LOCALAPPDATA%\Programs\tting-os\bin` · `%ProgramFiles%\Git\cmd` · `%LOCALAPPDATA%\Microsoft\WindowsApps` · `%USERPROFILE%\.local\bin`

`claude` · `codex` · `agy` 같은 에이전트 CLI 를 찾을 때 이 PATH 를 쓰고, 못 찾으면 Settings → Models 에 경로를 직접 지정하는 칸이 있다.

## 7. 데이터베이스

| 모드 | 기본 | 설명 |
|---|---|---|
| `embedded` | ✔ | 앱이 OS 별 PostgreSQL 17 + pgvector 바이너리를 사이드카로 싣는다. 데이터는 `~/.tting-os/data/pg`. 127.0.0.1:`db.port`, 비밀번호는 기동마다 무작위(메모리에만), `pg_hba` 는 127.0.0.1 `scram-sha-256` 만. 첫 기동에 `initdb` · DB 3개(app · memory · kg) · 롤(`kg_sync` · `kg_read`) 생성 |
| `external` | | 사용자 Postgres(Docker 포함). Settings → Advanced 에 주소 · 사용자, 비밀번호는 키 저장소 `db/password`. `pgvector` 확장이 없으면 `doctor` 실패 |

- 사이드카 바이너리는 CI 가 OS · 아키텍처별로 공식 PostgreSQL 바이너리에 pgvector 를 빌드해 넣고 SHA-256 을 `apps/scripts/sidecars.lock` 에 고정한다(08 §3).
- 메이저 업그레이드(17→18)는 앱이 `pg_upgrade` 를 돌리기 전에 `pg_dump` 백업을 `data/backup/` 에 만든다.
- Neo4j 는 Universe 와 같이 선택 사항이고 외부 연결만 지원한다(내장하지 않음).
- SQLite 로 바꾸는 안은 쓰지 않는다: Universe 의 pgvector HNSW · advisory lock · 마이그레이션을 그대로 옮겨 오는 이득이 사이드카 크기(약 40MB)보다 크다.

## 8. 파일 시스템 감시 · vault

- vault 변경 감시는 `notify` 크레이트(FSEvents · ReadDirectoryChangesW · inotify). Linux inotify 한도 부족이면 `doctor` 가 `fs.inotify.max_user_watches` 안내.
- vault 원격 동기화는 Universe 처럼 `aws` CLI 를 하위 프로세스로 부르지 않고 `object_store` 크레이트(S3 호환)로 바꾼다 — Windows 에 aws CLI 를 요구하지 않기 위해서. 자격은 키 저장소.

## 9. Run · worktree

Universe 의 Run 은 git worktree 와 `claude -p` 를 쓴다. OS 차이:

- git 은 사용자 설치본을 쓴다(없으면 `doctor` 가 설치 안내, Windows 는 Git for Windows). 앱은 git 을 싣지 않는다.
- Windows 경로 길이: worktree 를 `%USERPROFILE%\.tting-os\wt\<짧은 id>` 아래 만들고 `core.longpaths=true` 를 그 worktree 에만 설정.
- 엔진 프로세스 종료는 `kill_tree` (Windows 에서 `claude` 가 띄운 node 자식까지).

## 10. 시험

- CI 가 3 OS 에서 `cargo test` · 프런트 시험 · 내장 DB 기동 시험을 돈다(08 §1).
- `platform` 크레이트는 OS 별 시험 파일(`tests/windows.rs` 등)과 공통 계약 시험을 갖는다.
- 수동 확인 체크리스트(릴리스마다): 설치 → 첫 실행 → 로그인 → 플러그인 설치 → MCP OAuth 연결 → 재부팅 후 자동 시작 → 업데이트 → 삭제. 세 OS 각각.
