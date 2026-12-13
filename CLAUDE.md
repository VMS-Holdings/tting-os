# CLAUDE.md

tting-os 레포에서 일하는 AI 에이전트의 가이드다. Claude Code 가 아닌 에이전트는 [AGENTS.md](./AGENTS.md) 를 거쳐 이 파일을 읽는다.

- 무엇을 만드는지 · 왜 그렇게 만드는지는 [docs/design/](./docs/design/README.md) 이 정본이다. 코드를 쓰기 전에 해당 설계서를 읽는다.
- **비밀값을 커밋하지 않는다.** 예시 값도 실제 형식의 키 · 토큰을 쓰지 않는다(`<set in Settings>` 로 적는다). 설계서 02 §4.
- 사용자가 바꾸는 설정은 모두 Settings 화면에서 바꿀 수 있어야 한다. 설정 키를 더하면 같은 변경에서 화면 · 7개 언어 문구 · 시험을 함께 더한다. 설계서 02 §5.
- 화면 문구는 7개 언어(en · ja · zh-Hans · ko · es · fr · pt-BR)가 모두 있어야 한다. 설계서 06.
- OS 차이(`cfg(target_os)`)는 `platform` 모듈 밖에 쓰지 않는다. 설계서 07.
- 플러그인 코드는 이 레포가 아니라 `VMS-Holdings/tting-os-plugin` 에 둔다(시험용 `hello` 만 예외). 설계서 04.
