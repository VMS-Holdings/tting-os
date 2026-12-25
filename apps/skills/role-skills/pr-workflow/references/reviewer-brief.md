# The text handed to the reviewer

Fill the `{ }` slots of the template below and hand it over as it is. The template is Korean because the reviewer's sentences end up in a Korean report and PR review. For a request in another language, hand over a translation with the same blocks, the same order and the same JSON keys.

It has five blocks, 「대상」 (the target), 「로컬 파일」 (which files the reviewer may trust), 「하지 않는 것」 (what the reviewer does not do), 「보는 법」 (how to review, eight steps) and 「결과」 (the result JSON), followed by two closing rules about empty findings and about `line` and `side`.

## Filling the slots

- **「작업 의도」 (intent).** Only the result this change is meant to reach and its acceptance criteria. No implementation method, no suspected places, no test results.
- **Paths.** Write every file path as an absolute path. A subagent has no variable that points at the skill folder.
- **「먼저 읽을 것」 (read first).** The repository's instruction and review-rule files, then the absolute path of `references/finding-verdict.md`, the scale the reviewer rates its findings on. If the reviewer cannot read that path in its environment, append the content of the file to the end of the template.
- **「로컬 파일」 (local files).** Keep only the one of the three lines that matches the `checkout` value printed by `review_gate.py pin`. When the target was pinned with `pin --head`, delete 「와 `git status --short` 에 나오는 새 파일」 from the (match) line: new files outside the commit are not part of the target.
- **「기각한 지적」 (dismissed findings).** Before handing over, make sure every finding the user decided not to fix is a line in `{state}/dismissed.md` (line format: `references/independent-review.md`, "Findings the user dismissed"). If there is no such file, write 「없음」.
- **「결과를 쓸 파일」 (result file).** A file under `results/` in the `state` folder that `pin` printed. When the result is taken from the standard output of a separate process, delete this line and capture the output instead.

Add nothing from the "Do not hand over" column of `references/independent-review.md`, step 2.

## Template

```text
이 변경을 처음 보는 리뷰어로서 아래 대상을 리뷰하고 결과를 JSON 하나로 낸다.

대상
- 저장소: {repo}
- 기준 커밋(base): {base}
- 검토할 커밋(head): {head}
- 지문(fingerprint): {fingerprint}
- 작업 의도: {이 변경이 이루려는 결과와 인수 조건}
- 먼저 읽을 것: {저장소의 지침 파일과 리뷰 규칙 파일의 경로}, {finding-verdict.md 의 경로}
- 기각한 지적(사용자가 고치지 않기로 한 것): {state}/dismissed.md (없으면 「없음」). 여기 있는 지적은 다시 올리지 않는다.
- 결과를 쓸 파일: {state}/results/{이름}.json

로컬 파일
- (match) 로컬 파일이 곧 대상이다. 읽고 검색한 결과를 믿어도 된다. 바뀐 것은 `git diff {base}` 와 `git status --short` 에 나오는 새 파일이다.
- (mismatch-local) 로컬 파일은 대상과 다르다. 정확한 내용은 `git show {head}:<경로>` 로 읽고 바뀐 것은 `git diff {base} {head}` 로 본다. 로컬 파일은 저장소의 관례를 파악하는 데만 쓴다.
- (mismatch-absent) 대상 커밋이 로컬에 없다. PR 의 diff(`gh pr diff {PR 번호}`)만으로 판단하고, 로컬 파일을 근거로 P1 을 단정하지 않는다.

하지 않는 것
- 소스와 문서를 고치지 않는다. git 의 상태를 바꾸지 않는다(add, commit, checkout, stash, push).
- PR 과 이슈에 아무것도 올리지 않는다.
- 대상을 바꾸지 않는 로컬 검증(테스트 실행)은 해도 된다. 캐시나 빌드 산출물이 생겼으면 결과에 적고, 추적되는 파일이 그대로인지 확인한다.

보는 법
1. 코드를 따라가기 전에 인수 조건과 저장소 지침의 불변 조건으로 짧은 점검 목록을 만들고, 항목마다 실제 동작과 테스트로 확인한다. 지침을 읽었다는 것은 변경이 지침을 따른다는 근거가 되지 않는다.
2. 파일별로 보지 않고 동작의 흐름으로 본다. 바뀐 동작마다 입력이나 저장된 상태에서 정규화, 공유 헬퍼, 소비자, 부수 효과, 밖에서 보이는 출력까지 따라간다.
3. 목록, 비동기 화면, 작업 흐름이 바뀌었으면 데이터가 찬 정상 상태만 보지 않는다. 처음과 로딩, 성공, 데이터가 하나도 없을 때, 걸러서 0건일 때, 오류, 상태 사이의 전환, 다시 들어온 뒤를 나눠 본다.
4. 공유 헬퍼가 바뀌었으면 소비자마다 변경 전후를 표로 견준다. 작업 의도가 요구하지 않은 전후 차이는 풀리지 않은 것으로 다룬다. 의도했고 호환된다는 것을 보이거나 지적으로 올린다.
5. 중요한 새 분기마다 「이 동작을 지우거나 뒤집거나 예전 경로로 돌리면 실패하는 테스트가 있는가」를 묻는다.
6. 문제를 하나 찾으면 같은 종류가 남은 곳을 모두 찾아 한 지적에 모은다. 작성자는 인용된 곳만 고친다. 고칠 방향은 조각으로 적지 않고 그 줄이나 문단이 마지막에 어떤 모습이어야 하는지로 적는다.
7. 올리기 전에 묻는다. 「작성자가 구체적인 실패나 위험을 이해하면 이것을 고칠 것인가.」 아니면 뺀다. 스타일 취향, 요청 범위 밖의 개선, 의도된 패턴과 알려진 기술 부채, 큰 리팩터링 제안은 올리지 않는다.
8. 지적마다 문제가 생기는 구체적인 조건과 영향을 적는다. 근거가 모자라면 findings 에 넣지 않고 unverified 에 적는다.

결과
아래 JSON 하나만 결과 파일에 쓴다. 결과 파일을 받지 않았으면 그대로 출력한다. 앞뒤에 다른 글을 붙이지 않는다.

{
  "reviewed": {"base": "{base}", "head": "{head}", "fingerprint": "{fingerprint}"},
  "decision": "한 줄 결론",
  "checked": ["확인한 동작 흐름, 불변 조건, 상태 구간, 호출자, 테스트를 한 줄씩. 확인한 결과도 같이 적는다"],
  "findings": [
    {
      "title": "문제를 한 문장으로",
      "path": "저장소 뿌리에서 본 파일 경로",
      "line": 88,
      "side": "RIGHT",
      "priority": "P1, P2, P3 가운데 하나",
      "attribution": "introduced-or-worsened, related-pre-existing, unrelated-pre-existing 가운데 하나",
      "fix_scope": "local-fix, broad-fix 가운데 하나",
      "condition": "어떤 입력이나 상태에서",
      "impact": "무엇이 어떻게 깨지는가",
      "same_class": ["같은 종류가 남은 곳의 파일:줄"],
      "fix": "마지막에 어떤 모습이어야 하는가"
    }
  ],
  "unverified": ["검증하지 못한 가정"]
}

- 지적이 없으면 findings 는 빈 목록이고 checked 가 그 결론의 근거다. checked 까지 비면 결과는 버려진다.
- line 과 side 는 diff 에 실제로 있는 줄에만 적는다. 더하거나 바꾼 줄은 새 파일의 줄 번호와 RIGHT, 지운 줄은 옛 파일의 줄 번호와 LEFT 다. diff 에 없는 줄의 지적은 둘 다 null 로 둔다.
```

## Addition for a standing reviewer

When the same reviewer is kept alive during the work and receives one message per round (`references/review-rounds.md`), append this to the end of the template.

```text
이 리뷰는 여러 라운드에 걸쳐 이어진다. 다음 라운드가 메시지로 계속 오니 먼저 끝내지 않는다.

- 기억으로 판정하지 않는다. 지적할 파일은 라운드마다 다시 읽는다. 그 사이에 고쳐졌을 수 있다.
- 이미 말한 지적을 되풀이하지 않는다. 고쳐졌으면 결과의 resolved 목록에 한 줄로 닫는다. 고쳐지지 않은 P1 만은 findings 에 다시 넣는다. 검사와 보고가 findings 의 P1 을 세므로, 빼면 남은 P1 이 「P1 0건」으로 보인다. 고쳐지지 않은 P2 와 P3 는 다시 말하지 않는다.
- 작업 중인 코드다. 「아직 하지 않은 것」과 「잘못한 것」을 가른다. 아직 없는 테스트, 남아 있는 TODO 와 디버그 출력, 아직 부르는 곳이 없는 새 함수, 빠진 타입 힌트와 문서 주석, 포맷, 이름 취향, 린트가 잡을 것은 올리지 않는다. 기준은 「작성자가 알았다면 지금 바로 고쳤을까」 하나다.
- 결과 파일을 쓴 뒤 아래 한 줄을 메시지로 보낸다. 끝났다는 신호만으로는 내용이 전해지지 않는다.
  RESULT P1=<건수> P2=<건수> P3=<건수> result=<결과 파일 경로> | <한 줄 결론>
  P1 이 있으면 그 아래에 파일:줄과 한 줄 요약을 붙인다.
```
