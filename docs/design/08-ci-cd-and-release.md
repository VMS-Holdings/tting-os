# 08 — CI/CD · 릴리스

> 세 OS 에서 같은 시험을 돌리고, 서명된 묶음을 GitHub 릴리스로 낸다. **CI 에 있는 비밀은 서명 키뿐**이고, 그것도 보호된 `release` 환경에서만 읽는다. 모델 API 키 · tting 계정 · 서드파티 토큰은 CI 에 두지 않는다.

## 1. `ci.yml` — 모든 PR · main push

```yaml
name: ci
on: { push: { branches: [main] }, pull_request: {} }
concurrency: { group: "ci-${{ github.ref }}", cancel-in-progress: true }
permissions: { contents: read }

jobs:
  checks:                       # OS 무관 검사는 한 번만
    runs-on: ubuntu-latest
    defaults: { run: { working-directory: apps } }
    steps:
      - uses: actions/checkout@v4
      - uses: pnpm/action-setup@v4
        with: { package_json_file: apps/package.json }
      - uses: actions/setup-node@v4
        with: { node-version: 22, cache: pnpm, cache-dependency-path: apps/pnpm-lock.yaml }
      - run: pnpm install --frozen-lockfile
      - run: pnpm i18n:check                      # 06 §5
      - run: pnpm settings:check                  # 02 §5-2
      - run: bash scripts/check-cfg.sh            # 01 §7
      - run: pnpm -r typecheck && pnpm -r --if-present lint
      - name: 플러그인 레포 언어 목록과 같은가
        run: |
          curl -fsSL https://raw.githubusercontent.com/VMS-Holdings/tting-os-plugin/main/languages.json -o /tmp/plugin-languages.json || exit 0
          diff <(jq -S . locales/languages.json) <(jq -S . /tmp/plugin-languages.json)

  test:
    strategy:
      fail-fast: false
      matrix:
        os: [ubuntu-24.04, macos-15, windows-2025]
    runs-on: ${{ matrix.os }}
    defaults: { run: { working-directory: apps, shell: bash } }
    env: { CARGO_TERM_COLOR: always, CARGO_INCREMENTAL: "0" }
    steps:
      - uses: actions/checkout@v4
      - if: runner.os == 'Linux'
        run: sudo apt-get update && sudo apt-get install -y --no-install-recommends libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libsoup-3.0-dev libxdo-dev gnome-keyring dbus-x11
      - run: rustup show active-toolchain || rustup toolchain install
      - uses: Swatinem/rust-cache@v2
        with: { workspaces: "apps -> target", key: "${{ matrix.os }}" }
      - uses: pnpm/action-setup@v4
        with: { package_json_file: apps/package.json }
      - uses: actions/setup-node@v4
        with: { node-version: 22, cache: pnpm, cache-dependency-path: apps/pnpm-lock.yaml }
      - run: pnpm install --frozen-lockfile
      - run: bash scripts/sidecars.sh fetch           # 내장 Postgres + pgvector (lock 의 SHA-256 확인)
      - run: pnpm --filter @tting-os/desktop build
      - run: cargo clippy --workspace --all-targets -- -D warnings
      - name: cargo test (내장 DB 포함)
        env: { TTING_OS_TEST_DB: embedded }
        run: |
          if [ "$RUNNER_OS" = "Linux" ]; then dbus-run-session -- bash -c 'echo "" | gnome-keyring-daemon --unlock && cargo test --workspace'
          else cargo test --workspace; fi
      - run: pnpm -r --if-present test
```

키 저장소 시험은 OS 별 실제 저장소를 쓴다(Linux 는 CI 안에서 gnome-keyring 을 띄움). 시험이 쓰는 항목 이름은 `ai.tting.os.test.<ulid>` 이고 끝나면 지운다.

## 2. `secret-scan.yml` — 비밀 유출 차단

```yaml
name: secret-scan
on: { push: {}, pull_request: {}, schedule: [{ cron: "17 3 * * 1" }] }
permissions: { contents: read }
jobs:
  gitleaks:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with: { fetch-depth: 0 }
      - name: gitleaks (전체 이력)
        run: |
          docker run --rm -v "$PWD:/repo" ghcr.io/gitleaks/gitleaks:v8.21.2 \
            detect --source /repo --config /repo/.gitleaks.toml --redact --exit-code 1 --log-opts="--all"
```

- 브랜치 보호에서 `ci / checks` · `ci / test (3개)` · `secret-scan / gitleaks` 를 필수 체크로 둔다.
- GitHub 저장소 설정에서 **Secret scanning · Push protection** 을 켠다(공개 레포는 무료).
- 이 레포에 실제로 들어 있는 파일: `.github/workflows/secret-scan.yml` · `.gitleaks.toml` · `.gitignore`.

## 3. `app-release.yml` — 앱 묶음 · 서명 · 업데이트

태그 `app-v<semver>` 를 밀거나 `workflow_dispatch`. Universe 는 main push 마다 macOS 묶음을 냈지만, tting-os 는 공개 배포라 **태그로만** 낸다.

| 매트릭스 | 러너 | 산출물 |
|---|---|---|
| `windows-x64` | `windows-2025` | `tting-os_<ver>_x64-setup.exe` · `tting-os_<ver>_x64_en-US.msi` (+ 언어 변환 MST 6개) |
| `macos-arm64` | `macos-15` | `tting-os_<ver>_aarch64.dmg` · `.app.tar.gz`(업데이터) |
| `macos-x64` | `macos-15-intel` | `tting-os_<ver>_x64.dmg` · `.app.tar.gz` |
| `linux-x64` | `ubuntu-22.04` | `.AppImage` · `.deb` · `.rpm` |
| `linux-arm64` | `ubuntu-22.04-arm` | 같음 |

서명 · 공증 — 모두 GitHub `release` 환경 secret(보호 규칙: `app-v*` 태그만, 지정 승인자 1명):

| 무엇 | secret 이름 | 공개해도 되는 쪽 |
|---|---|---|
| macOS Developer ID 인증서 · 암호 | `APPLE_CERTIFICATE` · `APPLE_CERTIFICATE_PASSWORD` | — |
| 공증(App Store Connect API 키) | `APPLE_API_KEY` · `APPLE_API_KEY_ID` · `APPLE_API_ISSUER` | — |
| Windows 코드 서명 (Azure Trusted Signing) | `AZURE_CLIENT_ID` · `AZURE_TENANT_ID` · `AZURE_CLIENT_SECRET` · 계정 · 프로필 이름 | — |
| Tauri 업데이터 서명 키 | `TAURI_SIGNING_PRIVATE_KEY` · `…_PASSWORD` | 공개키는 `tauri.conf.json` `plugins.updater.pubkey` |
| Linux 패키지 GPG (선택) | `LINUX_GPG_KEY` | 공개키는 `docs/keys/` |

- 업데이터 주소: `https://github.com/VMS-Holdings/tting-os/releases/latest/download/latest.json` (앱 릴리스는 Latest 를 쓴다. 플러그인 레포는 쓰지 않는다).
- 사이드카(Postgres + pgvector)는 별도 워크플로 `sidecars.yml` 이 OS · 아키텍처별로 빌드해 `sidecars-v<pg>-<pgvector>` 릴리스로 올리고, 앱 빌드는 `apps/scripts/sidecars.lock` 의 SHA-256 으로 받아 확인한다.
- 릴리스 노트의 사용자용 부분은 영어 + 7개 언어 요약(`docs/release-notes/<ver>/<lang>.md`, i18n 검사 대상).

## 4. 비밀 · 권한 원칙

1. 워크플로 기본 `permissions: contents: read`. 쓰기는 릴리스 잡에서만 `contents: write`.
2. `pull_request_target` 를 쓰지 않는다(포크 PR 에 secret 노출 방지).
3. 서드파티 액션은 커밋 SHA 로 고정(Dependabot 이 갱신).
4. 로그에 secret 이 찍히지 않게 `::add-mask::` 를 서명 스크립트 시작에서 다시 건다.
5. 서명 키 회전 절차(`docs/RELEASING.md`): 새 키로 서명한 릴리스를 한 번 내되, 앱에는 새 · 옛 공개키를 둘 다 넣어 두고 다음 릴리스에서 옛 키를 뺀다. 플러그인 레지스트리 키도 같은 방식(04 §4-3).

## 5. 플러그인 레포 파이프라인

04 §6 의 `verify.yml` · `release.yml` · `registry.yml`. 요약:

```mermaid
flowchart LR
  PR["PR"] --> V["verify: 매니페스트 · 금지 파일 · gitleaks · i18n 게이트(바뀐 것)"]
  V -->|필수 체크| M["main"]
  M --> R["release: i18n 게이트(전체) → 통과 + 새 버전만 매트릭스 → 3 OS 빌드 → 태그 <id>-v<ver>"]
  R --> G["registry: 게이트 재검사 → registry.json(serial+1) → minisign 서명(release 환경) → registry-v<n>"]
  R -. 게이트 실패 플러그인 .-> X["매트릭스에서 제외 + 경고 + i18n-gate 이슈"]
  G -. 게이트 실패 플러그인 .-> D["delisted[] (reason: i18n)"]
```

## 6. 버전 규칙

| 대상 | 버전 | 태그 |
|---|---|---|
| 앱 | semver. `apps/Cargo.toml` `workspace.package.version` 과 `tauri.conf.json` 이 같아야 함(CI 검사) | `app-v<x.y.z>` |
| 플러그인 | `plugin.json` `version` semver | `<id>-v<x.y.z>` |
| 레지스트리 | 정수 serial | `registry-v<n>` |
| 사이드카 | PostgreSQL 버전-pgvector 버전 | `sidecars-v17.2-0.8.0` |
| 매니페스트 | `manifestVersion` 정수 | — |

## 7. 완료 정의 (릴리스 체크)

- [ ] `ci` · `secret-scan` 초록
- [ ] 3 OS 설치 → 첫 실행 → 업데이트 수동 확인(07 §10)
- [ ] 7개 언어 스냅숏 시험 통과
- [ ] 업데이터 `latest.json` 서명 확인
- [ ] 릴리스 자산에 `.sha256` 모두 있음
