# Counting review history and existing violations

Count before changing any code, reading only. Write every number with the commit it was counted on. A PR that merges in the meantime changes the numbers, so count again the same way at the start of each PR.

## Where to count

- Fetch the default branch and check it out apart: `git fetch origin <default branch>`, then `git worktree add --detach <temp dir> FETCH_HEAD`. Count there. The local checkout may be another branch or far behind; once it was 297 commits behind.
- See that the installed dependencies match the lock file of that commit. Borrowing what was installed locally once gave a test runner whose major version differed from the default branch. If they do not match, install from the lock file inside the checked-out folder.
- In a monorepo, count per package and report per package.

## Review findings and fix commits

Collect all three places: inline findings, review bodies, PR comments. Text written by review bots counts too.

```bash
R=<owner>/<repo>
gh pr list -R $R --state merged --limit 40 --json number,title,mergedAt > prs.json
for n in $(jq -r '.[].number' prs.json); do
  gh api "repos/$R/pulls/$n/comments" --paginate --jq ".[] | {pr: $n, kind: \"inline\", path, line, body}"
  gh api "repos/$R/pulls/$n/reviews" --paginate --jq ".[] | select(.body != \"\") | {pr: $n, kind: \"review\", body}"
  gh api "repos/$R/issues/$n/comments" --paginate --jq ".[] | {pr: $n, kind: \"issue\", body}"
done > review-comments.jsonl
git log --since='90 days ago' --format='%h %s' -i -E --grep '^(fix|revert)' FETCH_HEAD > fix-commits.txt
```

- Count findings and fix commits in the same classes. Name a class after what has to be fixed, for example 「외부 호출 재시도 누락」, 「주석이나 문서가 동작과 다름」, 「판정 로직 오류」, 「작업이 중간에 실패해 데이터가 일부만 남음」, 「조회 실패를 정상값(0, 빈 목록)으로 보임」, 「등록 목록에 안 넣음」, 「규칙 문서의 규칙 위반」 (one class per rule).
- For each class write the count and the PR numbers.
- Count as well how often each rule that exists only as text in the rules document was flagged.
- For each class name the mechanism: structure, type, lint, a test that reads source (`소스를 읽는 테스트`), a registry test (`등록 목록 테스트`). If no machine can stop it, write why.
- State the reach of a finding only after confirming that a real entry point (an API, a batch, a scheduled job) reaches the code it points at.

A repository without reviews written by people uses these, in this order:

1. Rules that exist only as text in the rules document and the README. Rules such as 「이 디렉터리는 저 디렉터리를 import 하지 않는다」 or 「파일 쓰기와 외부 호출은 정해진 모듈 하나에서만 한다」 can move into lint.
2. The history of `fix` and `revert` commits, grouped by what was fixed.
3. Files fixed again and again. Find them with `git log --format= --name-only -- <directory> | grep . | sort | uniq -c | sort -rn | head` and read the fix commits of those files.

## What a machine checks today

Read every place where rules are written: the rules document, the review guide, the instructions given to a review bot. Make a table: for each rule, whether a check enforces it, and how often it was flagged above. Count the differences between local and CI with "Count the differences first" in `references/ci-parity.md`.

## Bypass marks and the count of a rule to switch on

A bypass mark is a place that went around a rule: an inline comment that disables a check, a type-ignore directive, a type assertion, direct access that skips the designated module. When the rule is switched on, this number is the number of existing violations.

- Leave out generated code and code copied in from outside. Once 4,940 lint-disabling comments were almost all generated code.
- `grep` also counts characters inside strings and comments. When the exact number matters, count with a parser of the language.
- Count a compiler option you want to switch on by passing it on the command line, without editing the configuration, and subtract the errors of a run without it. In one repository 61 of the 193 errors with the option were configuration errors that appear without it too.
- Count a lint rule you want to switch on from the command line as well. A rule with 0 hits can be switched on at once. Check whether the linter reports violations it already suppresses or that are disabled inline in a separate field, and add those.

## Comment count and sample

This is the material for deciding whether to go as far as moving comments into tests. Count the comments of the product code in groups ("A ceiling on the comment count" in `references/comments-to-tests.md`), take a sample at even intervals from the sorted list, read it and sort it into five classes: `코드를 다시 말함` (restates the code), `코드로 알 수 없는 이유` (a reason the code cannot tell), `지켜야 할 조건` (a condition to keep), `우회 사유` (the reason for a bypass), `공개 함수 설명` (a description of a public function; see whether name and types are enough). Separator lines and step-number comments, which a pattern finds, are counted on their own. Sample results differ a lot between repositories; measured values are in the same file under "How much goes away, and what is gained".

When 「주석이나 문서가 동작과 다름」 is a recurring finding, also count the share of sampled comments that differ from the code. In that case reducing comments is a mechanism against that mistake.

## Plan for measuring the effect

Settle it during the survey. If the classes are drawn differently later, the count after the merges cannot be compared, so leave the class names and an example of each judgment in the survey.

To check further, pick a few past requests in which the mistake appeared and have an agent do them again in a copy with the check and a copy without. That shows whether the check really stops the mistake.
