# 04 — Plugin

> 플러그인은 **tting-os 전용**이다. 코드는 공개 레포 **`VMS-Holdings/tting-os-plugin`** 에 있고, tting-os 는 그 레포의 **GitHub 릴리스에 올라간 묶음만** 받아 설치한다. 소스를 빌드하거나 다른 주소에서 받지 않는다.
> 런타임(별도 프로세스 · stdio JSON-RPC · 설정 7종 · 스킬 3단 우선순위 · 페이지 CSP · Range 206 · iframe postMessage)은 Universe 플러그인 규약 v1 과 같다. 여기에는 **달라지는 것**만 적는다.

## 1. 전체 그림

```mermaid
flowchart LR
  subgraph PR["VMS-Holdings/tting-os-plugin (공개)"]
    SRC["plugins/<id>/\nplugin.json · locales/ · src/ · skills/ · ui/"]
    CI["GitHub Actions\nverify → i18n-gate → build(3 OS) → sign → release"]
    REL["Releases\n<id>-v<x.y.z>: 묶음 + .sha256\nregistry-v<n>: registry.json + registry.json.sig"]
  end
  subgraph OS["tting-os (사용자 컴퓨터)"]
    REG["plugins 모듈\n서명 검증 · 해시 검증"]
    HOST["플러그인 호스트\n(프로세스 · 설정 · 비밀 · 다국어)"]
    CLI["tting-os plugin-mcp <id>"]
  end
  SRC --> CI --> REL
  REL -->|registry.json + .sig| REG
  REL -->|묶음 (레지스트리에 적힌 URL · SHA-256 만)| REG --> HOST
  CLI --> HOST
```

## 2. 플러그인 레포 구조 (`tting-os-plugin`)

```text
tting-os-plugin/
├── README.md · CONTRIBUTING.md · SECURITY.md
├── languages.json                 # 필수 언어 목록 — tting-os 와 같은 7개 (§6)
├── registry/
│   ├── public-key.txt             # 레지스트리 서명 공개키 (minisign ed25519)
│   └── channels.json              # stable · beta 채널별 포함 규칙
├── scripts/
│   ├── verify-plugin.ts           # 매니페스트 스키마 · 경로 · 크기 · 금지 파일
│   ├── i18n-gate.ts               # §6
│   ├── package.ts                 # 묶음 만들기 (OS 별)
│   └── build-registry.ts          # 릴리스 목록 → registry.json
├── sdk/                           # tting-os 앱 레포의 sdk 를 버전 고정해 씀 (git 태그 의존)
├── plugins/
│   └── <id>/
│       ├── plugin.json
│       ├── locales/{en,ja,zh-Hans,ko,es,fr,pt-BR}.json
│       ├── src/ …                 # Rust · TS · Python 무엇이든. 결과는 bin/<server>
│       ├── ui/                    # 선택. 정적 파일
│       ├── skills/<name>/SKILL.md  # 선택. 모델용 지침 (영어 원문 + 선택 번역)
│       └── CHANGELOG.md
└── .github/workflows/
    ├── verify.yml                 # PR: 바뀐 플러그인 검사 + i18n 게이트
    ├── release.yml                # main: 게이트 통과 + 새 버전인 플러그인만 묶어 발행
    └── registry.yml               # 릴리스가 바뀌면 registry.json 다시 만들어 서명 · 발행
```

## 3. 매니페스트 `plugin.json` (tting-os v1)

Universe 매니페스트(apiVersion 1~3 기능 전부)에 tting-os 필드를 더한 것을 **tting-os 매니페스트 v1** 로 다시 번호 매긴다. tting-os 는 Universe 플러그인을 직접 받지 않는다.

```jsonc
{
  "id": "voice",                          // /^[a-z][a-z0-9_]{1,40}$/
  "version": "1.2.0",                     // semver
  "manifestVersion": 1,                   // tting-os 매니페스트 버전. 앱이 모르면 설치 거부
  "minAppVersion": "0.3.0",               // 이보다 낮은 앱에는 레지스트리가 숨긴다
  "name": "$t:name",                      // 사람에게 보이는 모든 글은 $t:<키> (locales/<lang>.json)
  "description": "$t:description",
  "publisher": "tting official",
  "server": { "bin": "bin/voice", "args": [] },   // 플랫폼 묶음 안의 실행 파일 (Windows 는 bin/voice.exe 를 호스트가 고른다)
  "ui": "ui/index.html",                  // 없으면 null
  "menu": { "section": "tools", "label": "$t:menu" },
  "slots": ["today"],
  "settings": [
    { "key": "speed", "type": "number", "label": "$t:settings.speed", "description": "$t:settings.speed_desc", "default": 1.5, "min": 0.5, "max": 3 },
    { "key": "model", "type": "model", "label": "$t:settings.model", "options": ["off"], "default": "claude-haiku-5-5" },
    { "key": "api_key", "type": "secret", "label": "$t:settings.api_key", "description": "$t:settings.api_key_desc", "required": false }
  ],
  "mcp": { "name": "voice", "args": ["mcp"] },     // 선택. 독립 stdio MCP
  "requires": {                                     // 선택. 다른 플러그인 · 서드파티 MCP
    "plugins": [{ "id": "media", "range": "^1" }],
    "mcp": [{ "provider": "notion", "scopes": [] }]
  },
  "permissions": {                                  // 사용자에게 설치 전에 보인다
    "network": ["api.example.com"],                 // 플러그인이 직접 부르는 호스트 (표시용 + 리뷰 기준)
    "filesystem": ["data", "vault:read"],           // data = 자기 데이터 폴더, vault:read|write
    "run": ["ffmpeg"]                               // host.run 으로 부를 실행 파일 허용 목록
  },
  "platforms": ["windows-x64", "macos-arm64", "macos-x64", "linux-x64", "linux-arm64"]
}
```

설정 타입은 Universe 7종(`select` · `toggle` · `text` · `time` · `number` · `vault` · `model`)에 **`secret`** 을 더해 8종이다.

- `secret` 값은 `config.yml` 에 쓰지 않고 키 저장소 `plugins/<id>/<key>` 에 둔다. `plugins.configure` 로는 설정할 수 없고 `plugins.set_secret` 으로만.
- 플러그인은 `host.secret { key }` 역요청으로 자기 키만 읽는다. 값은 응답으로만 가고 로그에 남지 않는다(호스트 로그는 `host.secret` 응답을 기록하지 않는다).

## 4. 릴리스 · 레지스트리 · 서명

### 4-1. 릴리스 자산

| 태그 | 자산 |
|---|---|
| `<id>-v<x.y.z>` | `<id>-<ver>-<platform>.tar.gz` (Windows 도 tar.gz — 호스트가 직접 푼다), 플랫폼 무관이면 `<id>-<ver>-any.tar.gz`, 각 `.sha256` |
| `registry-v<n>` (n 은 1씩 증가) | `registry.json` · `registry.json.minisig` |

Latest 표시는 쓰지 않는다(`--latest=false`). 앱은 "가장 큰 `registry-v<n>`" 만 본다.

### 4-2. `registry.json`

```jsonc
{
  "schema": 1,
  "serial": 42,                              // registry-v<n> 의 n. 앱은 줄어드는 serial 을 거절 (롤백 공격 차단)
  "generated_at": "2026-12-13T09:00:00Z",
  "repo": "VMS-Holdings/tting-os-plugin",
  "plugins": [
    {
      "id": "voice",
      "channel": "stable",
      "name": { "en": "Voice", "ja": "ボイス", "zh-Hans": "语音", "ko": "음성", "es": "Voz", "fr": "Voix", "pt-BR": "Voz" },
      "description": { "en": "…", "ja": "…", "zh-Hans": "…", "ko": "…", "es": "…", "fr": "…", "pt-BR": "…" },
      "versions": [
        {
          "version": "1.2.0",
          "manifestVersion": 1,
          "minAppVersion": "0.3.0",
          "assets": {
            "macos-arm64": { "url": "https://github.com/VMS-Holdings/tting-os-plugin/releases/download/voice-v1.2.0/voice-1.2.0-macos-arm64.tar.gz", "sha256": "…", "size": 1834221 },
            "windows-x64": { "url": "…", "sha256": "…", "size": 2011230 }
          }
        }
      ]
    }
  ],
  "delisted": [{ "id": "old_tool", "reason": "i18n" }]   // §6-3
}
```

### 4-3. 앱 쪽 검증 순서 (경계 ⑭)

1. `GET https://api.github.com/repos/<repo>/releases?per_page=100` 로 `registry-v*` 중 가장 큰 것을 찾는다. 토큰 없이(공개 레포, 시간당 60회) 부르고, `plugins.github_token` 이 있으면 쓴다. 결과는 `plugin_registry_cache` 에 6시간.
2. `registry.json` 과 `.minisig` 을 받아 **앱에 박은 공개키**(`apps/src/modules/plugins/src/keys.rs`, 키 회전용으로 2개까지)로 검증한다. 실패 → 이전 캐시 유지 + `doctor` 경고.
3. `repo` 필드가 설정한 레포와 같아야 한다. `serial` 이 캐시보다 작으면 거절.
4. 설치 · 업데이트할 때 자산 URL 은 `https://github.com/<repo>/releases/download/` 로 시작해야 하고, 받은 파일 SHA-256 이 레지스트리 값과 같아야 푼다. 레포의 `.sha256` 파일은 보조 확인용이다(레지스트리가 정본).
5. 압축 풀기: 경로 탈출 · 심볼릭 링크 · 장치 파일 거절, 합계 500MB 제한. `~/.tting-os/plugins/<id>/<ver>/` 에 원자적으로(임시 폴더 → rename).

개발 모드 `TTING_OS_PLUGIN_DEV=/abs/a:/abs/b` 는 Universe 와 같이 폴더를 바로 쓴다. 화면에 "개발 플러그인" 띠.

### 4-4. 설치 · 업데이트 · 롤백

Universe 와 같다: 설치 · 업데이트 · 삭제는 직렬 큐, 새 버전 `activate` 실패 → 이전 버전 재기동 + `state.json` 에 오류. 자동 업데이트는 24시간마다 레지스트리를 보고 `channel` · `minAppVersion` 이 맞는 최신으로.

**delisted 처리**: 설치된 플러그인이 레지스트리 `delisted` 에 있거나 목록에서 사라지면 — 계속 돌리되 자동 업데이트를 멈추고 Plugins 화면에 "더 이상 배포되지 않음" 표시. 사유가 `security` 면 즉시 끄고(`enabled=false`) 알림.

## 5. 프로세스 규약 차이

Universe 규약 v1 에서 바뀌는 것:

| 항목 | Universe | tting-os |
|---|---|---|
| 환경변수 | `UNIVERSE_PLUGIN_*` · `UNIVERSE_ENV_FILE` | `TTING_OS_PLUGIN_ID` · `_VERSION` · `_DIR` · `_DATA` · `TTING_OS_SKILLS_DIR` · `TTING_OS_LANG`. `.env` 경로는 넘기지 않는다 |
| `host` 객체 | … `env_file` … | `env_file` 삭제, `lang`(현재 화면 언어) · `platform`(`windows-x64` 등) · `paths_sep` 추가 |
| 역요청 | `host.config` · `models` · `model_json` · `run` · `say` · `notify` · `plugins.call` | + `host.secret { key }` · `host.t { key, vars }`(앱 공용 문구) · `host.oauth_token { provider }`(§5-1) |
| `host.run` | 셸 없이 실행 | 같음 + 매니페스트 `permissions.run` 밖의 실행 파일 거절 + Windows 에서 `.cmd`/`.bat` 직접 실행 금지 |
| `host.notify` | `{ text, level }` | `{ key, vars, level }` — 플러그인 locales 키. 글자 그대로는 받지 않는다 |
| `config_changed` | 섹션 | 같음 + 언어가 바뀌면 `lang_changed { lang }` |
| 페이지 · UI | `universe-plugin://` | `tting-os-plugin://<id>/` (Tauri 커스텀 프로토콜). `init` 에 `lang` · `dir`(ltr) · `locale_messages`(플러그인 자기 문구) 를 싣는다 |

### 5-1. 플러그인이 서드파티 MCP 를 쓸 때

플러그인은 OAuth 를 스스로 하지 않는다. 매니페스트 `requires.mcp` 로 선언하면 tting-os 가 05 의 흐름으로 연결하고, 플러그인은 `host.oauth_token { provider }` 로 **짧게 쓰는 액세스 토큰**만 받는다(갱신은 앱 단일 갱신자). 연결이 없으면 `-32001 not_connected` → 플러그인 화면이 "연결하기" 버튼을 띄운다(`go` 메시지로 Settings → Connections).

## 6. 다국어 게이트 — 7개 언어가 없으면 걷어낸다

### 6-1. 기준

플러그인이 통과해야 하는 것(`scripts/i18n-gate.ts`):

1. `locales/` 에 `languages.json` 의 7개 파일이 모두 있다: `en` · `ja` · `zh-Hans` · `ko` · `es` · `fr` · `pt-BR`.
2. 키 집합이 7개 모두 같다(기준 `en`). 빈 문자열 · 공백만 있는 값이 없다.
3. 자리표(`{name}`)와 복수형 키(`_one` · `_other` 등 CLDR 범주)가 언어마다 맞는다.
4. `plugin.json` 의 `$t:` 참조가 모두 `en.json` 에 있고, 사람에게 보이는 필드(`name` · `description` · `menu.label` · `settings[].label|description` · `select` 의 `optionLabels`)가 `$t:` 가 아닌 글자 그대로면 실패.
5. `ui/` 가 있으면 HTML · JS 번들에 화면 문구 리터럴이 없다(허용 목록 밖의 문자 3자 이상 영문 · 한글 · 가나 · 한자 리터럴 탐지, `data-i18n` 키 사용 확인).
6. `en` 과 글자가 똑같은 값은 언어마다 전체의 10% 이하(브랜드 · 고유명사는 `locales/_untranslated.json` 허용 목록).

### 6-2. 걷어내는 방식 (GitHub Actions)

- **PR (`verify.yml`)**: 바뀐 플러그인이 게이트에 실패하면 체크 실패 → 머지 불가(브랜치 보호 필수 체크).
- **릴리스 (`release.yml`)**: main 에 들어온 뒤에도 모든 플러그인을 다시 게이트에 돌린다. **통과하지 못한 플러그인은 빌드 매트릭스에서 빠진다** — 묶지 않고, 태그를 만들지 않고, 릴리스를 올리지 않는다. 걸러진 목록과 이유는 잡 요약에 남기고 `i18n-gate` 라벨 이슈를 하나 열거나 갱신한다.
- **레지스트리 (`registry.yml`)**: 레지스트리를 만들 때도 게이트를 다시 돌려, 실패한 플러그인은 `plugins[]` 에서 빼고 `delisted[]` 에 `reason: "i18n"` 으로 올린다. 그래서 언어 파일이 깨진 채 예전에 나간 버전도 사용자 앱의 카탈로그에서 사라진다.
- 필수 언어 목록의 정본은 `languages.json` 하나다. tting-os 앱 레포의 `apps/locales/languages.json` 과 같아야 하며, 앱 레포 CI 가 플러그인 레포의 파일을 받아 비교한다.

`release.yml` 의 핵심(Universe `plugin-release.yml` 을 고친 것):

```yaml
name: release
on:
  push: { branches: [main], paths: ["plugins/**", "languages.json"] }
  workflow_dispatch:
permissions: { contents: write, issues: write }
concurrency: { group: release, cancel-in-progress: false }

jobs:
  plan:
    runs-on: ubuntu-latest
    outputs: { matrix: "${{ steps.plan.outputs.matrix }}", any: "${{ steps.plan.outputs.any }}" }
    steps:
      - uses: actions/checkout@v4
        with: { fetch-depth: 0 }
      - uses: actions/setup-node@v4
        with: { node-version: 22 }
      - run: npm ci
      - id: gate
        name: i18n gate (전체)
        run: npx tsx scripts/i18n-gate.ts --all --json > gate.json
      - id: plan
        env: { GH_TOKEN: "${{ github.token }}" }
        run: |
          set -euo pipefail
          items=()
          for id in $(jq -r '.passed[]' gate.json); do
            ver="$(jq -r .version "plugins/$id/plugin.json")"
            git ls-remote --exit-code --tags origin "refs/tags/$id-v$ver" >/dev/null && continue
            for p in $(jq -r '.platforms[]' "plugins/$id/plugin.json"); do
              items+=("$(jq -cn --arg id "$id" --arg ver "$ver" --arg p "$p" '{id:$id,ver:$ver,platform:$p}')")
            done
          done
          jq -r '.failed[] | "::warning::\(.id) 는 7개 언어 게이트 실패로 릴리스에서 뺐다: \(.reasons | join(", "))"' gate.json
          if [ ${#items[@]} -eq 0 ]; then echo 'matrix={"include":[]}' >> "$GITHUB_OUTPUT"; echo any=false >> "$GITHUB_OUTPUT"
          else printf '%s\n' "${items[@]}" | jq -cs '{include:.}' | sed 's/^/matrix=/' >> "$GITHUB_OUTPUT"; echo any=true >> "$GITHUB_OUTPUT"; fi
      - name: 걸러진 플러그인 이슈
        if: always()
        env: { GH_TOKEN: "${{ github.token }}" }
        run: npx tsx scripts/report-gate-issue.ts gate.json

  build:
    needs: plan
    if: needs.plan.outputs.any == 'true'
    strategy:
      fail-fast: false
      matrix: ${{ fromJson(needs.plan.outputs.matrix) }}
    runs-on: ${{ startsWith(matrix.platform,'windows') && 'windows-latest' || startsWith(matrix.platform,'macos') && 'macos-15' || matrix.platform == 'linux-arm64' && 'ubuntu-24.04-arm' || 'ubuntu-latest' }}
    steps:
      - uses: actions/checkout@v4
      - run: npx tsx scripts/package.ts ${{ matrix.id }} --platform ${{ matrix.platform }}
      - uses: actions/upload-artifact@v4
        with: { name: "${{ matrix.id }}-${{ matrix.platform }}", path: "dist/${{ matrix.id }}/*" }

  publish:
    needs: [plan, build]
    runs-on: ubuntu-latest
    steps:
      - uses: actions/download-artifact@v4
        with: { path: dist }
      - env: { GH_TOKEN: "${{ github.token }}" }
        run: npx tsx scripts/publish.ts dist   # 플러그인별로 태그 하나에 모든 플랫폼 자산을 올린다, --latest=false

  registry:
    needs: publish
    uses: ./.github/workflows/registry.yml
    secrets: inherit
```

`registry.yml` 은 `release` 환경(보호 규칙: main 전용 · 지정 검토자)에서만 서명 키 `REGISTRY_MINISIGN_KEY` 를 읽는다. 키는 GitHub encrypted secret 에만 있고 로그에 찍지 않는다.

## 7. 플러그인 레포 보안 리뷰 기준

1. 비밀값 · 테스트용 토큰 커밋 금지 — 레포에 `gitleaks` 필수 체크.
2. 묶음에 들어가는 파일 허용 목록(`bin/` · `ui/` · `skills/` · `locales/` · `plugin.json` · `LICENSE*`).
3. `permissions.network` 에 없는 호스트를 부르는 코드는 리뷰에서 거절(자동 탐지는 보조).
4. 사용자 데이터를 밖으로 보내는 플러그인은 설정에 끄는 스위치가 있어야 한다.
5. 서드파티 MCP 는 `requires.mcp` 로만. 플러그인이 자체 OAuth 클라이언트 시크릿을 갖지 않는다.

## 8. 독립 stdio MCP — CLI 심

Universe 는 `<data>/bin/<name>-mcp` bash 스크립트를 썼다. Windows 에는 bash 가 없으므로 **tting-os CLI 가 심 역할**을 한다.

```bash
# 모든 OS 같은 명령 (CLI 는 설치 때 PATH 에 들어간다, 07 §5)
claude mcp add --scope user tting-os-voice -- tting-os plugin-mcp voice
```

- `tting-os plugin-mcp <id>` 는 `plugins/state.json` 에서 현재 버전을 읽어 그 버전의 `server.bin` 을 `mcp.args` 로 실행하고 stdin/stdout 을 그대로 잇는다. 플러그인이 업데이트돼도 등록 명령은 그대로다.
- 앱 서버가 꺼져 있어도 동작한다. 설정은 Universe 처럼 `<data>/settings.json` 스냅샷을 읽는다. **스냅샷에 비밀은 없다.** MCP 프로세스가 비밀이 필요하면 CLI 가 키 저장소에서 읽어 stdin 첫 줄 `{"jsonrpc":"2.0","method":"tting_os/secrets","params":{…}}` 로 한 번 넘긴다(환경변수 · 파일 금지).
- 데스크톱 Plugins 화면에 클라이언트별(Claude Code · Codex · Gemini CLI · 일반) 복사 명령을 보인다(`plugins.mcp_command`).

## 9. 시험 시나리오

1. 서명이 틀린 `registry.json` → 카탈로그는 이전 캐시, `doctor` 실패 항목.
2. 레지스트리 SHA-256 과 다른 자산 → 설치 거절, 디스크에 아무것도 남지 않음.
3. `serial` 이 줄어든 레지스트리 → 거절.
4. `ko.json` 이 빠진 플러그인 PR → `verify` 실패. 강제로 main 에 들어가도 `release` 가 빼고, `registry` 가 `delisted` 로 올린다. 이미 설치한 사용자는 "더 이상 배포되지 않음" 표시, 동작은 유지.
5. Windows 에서 `plugin-mcp` 로 등록한 MCP 가 업데이트 뒤에도 같은 명령으로 뜬다.
6. `type: secret` 설정을 `plugins.configure` 로 넣으면 `Invalid`. `config.yml` 에 아무것도 쓰이지 않는다.
7. 플러그인이 `host.secret` 으로 다른 플러그인 키를 요청 → `Forbidden`.
