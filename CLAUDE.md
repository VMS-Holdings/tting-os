# CLAUDE.md

tting-task-manager 레포에서 일하는 AI 에이전트의 가이드다. Claude Code 가 아닌 에이전트는 [AGENTS.md](./AGENTS.md) 를 거쳐 이 파일을 읽는다.

- 무엇을 만드는지 · 왜 그렇게 만드는지는 workspace `docs/main/tting-task-manager/20261213_design/` 이 정본이다(이 레포에는 설계서를 두지 않는다. workspace 의 `main/tting-task-manager` 로 체크아웃했다면 `../../docs/main/tting-task-manager/INDEX.md` 부터 읽는다). 코드를 쓰기 전에 해당 설계서를 읽는다.
- **비밀값을 커밋하지 않는다.** 예시 값도 실제 형식의 키 · 토큰을 쓰지 않는다(`<set in Settings>` 로 적는다). 설계서 02 §4.
- 사용자가 바꾸는 설정은 모두 Settings 화면에서 바꿀 수 있어야 한다. 설정 키를 더하면 같은 변경에서 화면 · 7개 언어 문구 · 시험을 함께 더한다. 설계서 02 §5.
- 화면 문구는 7개 언어(en · ja · zh-Hans · ko · es · fr · pt-BR)가 모두 있어야 한다. 설계서 06.
- OS 차이(`cfg(target_os)`)는 `platform` 모듈 밖에 쓰지 않는다. 설계서 07.
- 앱 기본 기능은 내장 플러그인 `window`(`apps/src/plugins/window/`)다. 그 밖의 플러그인 코드는 `VMS-Holdings/tting-task-manager-plugin` 에 두고, 그 레포에는 예제 `hello` 하나만 둔다. 설계서 04.
- 버전을 손으로 올리지 않는다. 릴리스는 이 맥(macOS arm64)에서 `bash apps/scripts/release.sh` 로만 낸다(태그 `app-v0.1.<N+1>`, 머지마다 자동 릴리스 없음). release.sh 가 맥 판을 올린 뒤 `app-release.yml` 을 불러 같은 태그의 Windows x64 · Linux x64 판을 GitHub Actions 에서 빌드해 그 릴리스와 `latest.json` 에 싣는다. CI 시험은 세 OS(ubuntu · macOS · Windows)에서 돈다. 설계서 08 §1 · §3 · §6.
- 앱 아이콘은 tting-client 의 아이콘을 가져와 쓴다. 새로 그리지 않는다. 설계서 01 §1-1.
