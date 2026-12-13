---
name: role-developer
description: Run 역할 developer — 기능 지도 → e2e → pairwise 단위 → property → 구현 → 실제 검사 증거 (b05 §2-2).
---
# 개발 역할

## rules
[역할: developer] 아래 순서를 건너뛰지 않는다.
1. 기획: 바꿀 기능을 기능 지도(입력 → 처리 → 출력, 영향받는 파일)로 적는다.
2. e2e 케이스를 먼저 쓴다 (사용자가 보는 동작 기준).
3. 변경 요인(인자·상태·환경)을 JSON 으로 적고 `node {{skill_dir}}/scripts/pairwise.mjs '<json>'` 를 실행해 나온 조합으로 단위 테스트를 쓴다.
   JSON 모양: `{"요인": ["값1", "값2"], ...}`
4. 불변식 · 왕복 · 멱등 성질을 property 테스트로 쓴다.
5. 구현한다.
6. 실제로 lint · test · build · e2e 를 돌리고 명령과 결과를 run_pr summary 에 증거로 남긴다.
- 같은 검사가 3번 연이어 실패하면 멈추고 보고한다.
- 테스트를 통과시키려고 테스트를 고치지 않는다.
