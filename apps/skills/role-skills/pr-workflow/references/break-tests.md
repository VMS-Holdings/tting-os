# Breaking a check to see that it catches

Before writing that a check or a test protects a condition, put in a change that breaks that condition on purpose and watch the check fail.

## How to break a condition

- **Break in a temporary copy.** Commit the implementation so far, check that commit out with `git worktree add --detach <temp dir> HEAD`, and break there. Breaking in the working folder and going back with `git checkout`, `git restore` or `git stash` once took the uncommitted implementation back as well. After that, three of four break runs ran against the original code without the implementation, and nothing showed it.
- **Restore and compare.** Put the broken file back from a copy made before breaking, confirm with `cmp` that it is identical, then go to the next case.
- **One sub-condition at a time.** 「시작일 포함, 종료일 제외」 is broken once at the start and once at the end. Replacing the whole function with `() => false`, or a branch with `if (false)`, fails without telling which sub-condition caused it. Breaking only part leaves the rest unchecked.
- **The change has to break that condition.** A failure caused by changing something else is no grounds.

In one PR, of 8 condition comments marked "protected by a test", 5 had been broken wholesale and 3 only in part of their sub-conditions. When a reviewer broke each sub-condition again, every one of the 8 had some sub-condition that could be broken with the tests still passing. Both the implementer's and the reviewer's instructions said "break each sub-condition". So the result is written as a table with these four columns.

```markdown
| 대상(파일:줄) | 하위 조건 | 깬 변경 | 결과 |
|---|---|---|---|
```

- `대상(파일:줄)`: where the condition is written.
- `하위 조건`: one piece of the sentence that states the condition, copied as written.
- `깬 변경`: what was changed into what.
- `결과`: the name of the test that failed, or 「통과」 (passed).

One row holds one sub-condition and one breaking change. If any sub-condition says 「통과」, no test protects that condition.

## What does not count as a protecting test

- **Only a snapshot of the full SQL text fails.** Updating the snapshot removes the condition with it. Add a test that looks at the condition itself, for example that both queries contain a predicate built from the same list of rules.
- **The test compares a value the real call path does not use.** A test added to keep a cache lifetime and a job interval in step compared against a different lifetime than the one the job uses. Changing that value fails the test, so it looks protective, while breaking the real pair fails nothing. Grep the callers of the constant a new test compares and see that the real path uses it.
- **The test runs on simple data only.** With one value, sum, average and maximum are equal. When the maximum is the last value, "maximum" and "last" cannot be told apart. Equal shares do not distinguish allocation methods, and a factor of 1 does not show whether it was multiplied. Choose data that fails when the aggregation or the factor is swapped.
- **The test asserts today's behavior as correct.** It passes when that behavior is a bug, and from then on the change that fixes the bug looks like a test failure. A reviewer reads what the test calls normal and judges separately whether that is right. An implementer who finds today's behavior suspicious reports it instead of fixing it in a test.

## After adding a test

- Clear a mock shared at file level in every test. If a new test that does not clear it runs first, an existing test sees the leftover calls and fails. Run the file that got new tests in shuffled order with the seeds 1 to 12. Run the default branch with the same seeds to tell whether the order dependence was already there.
- Run the file 20 times or more. A test that fails now and then shows only when its file runs dozens of times. One that failed 3 times in 40 had a test server bound to an IPv6 address while requests went to `127.0.0.1`; after the fix it failed 0 times in 60.
- Let no real external request out. A stub that intercepts requests throws on an address it does not know.

## When moving structure

- Before the move, write a test that pins today's behavior: number of calls, wait times, logs, the errors thrown. After the move it has to pass unchanged.
- Damage the moved code on purpose and see that the test catches it, for example lower the retry count from 6 to 5, or remove the jitter.
- Code that does not fit the shape of the new structure is not forced in. Leave it and give the reason in the PR body. A loop that retries while confirming by job ID whether the write landed was left that way.

## Measuring detection power with planted errors

After the checks are built, plant errors one at a time in the product code of a temporary copy and see whether a test fails. Do not stop at errors the implementer planted: a reviewer who took no part in the implementation thinks up new ones and plants them.

"All 16 errors I planted were caught" is circular: the checks were built by looking at the errors that got through. In that repository, of 21 errors a reviewer newly planted on the same checks, the new property checks alone caught 9, and together with the existing tests 2 still passed: a sum of high-precision numbers that became NaN, and a query for month 13 in December. Strengthen the tests for every error that passed.

## Property checks for code that splits by ratio

- **When.** Code that splits an amount or a quantity by ratio, or computes pro rata, where a condition has to hold whatever the input. Code that only multiplies per row is covered by fixed examples.
- **Properties.** The parts add up to the original total (tolerance at floating-point level). Nothing is negative. Shuffling the input order gives the same result. It holds in months of 28, 29, 30 and 31 days and in December.
- **Input.** Mix very small shares, rows that are not classified, an empty distribution, and several targets with the same key. Build mock responses of an external system in the type the real client returns; for a high-precision number type, use that object. Constants such as an exchange rate get a realistic value with decimals: with an integer rate, an error that leaves the rate out passes.
- **Method.** Start without a new dependency, with a random loop over fixed seeds. The failure message prints which of the seeds failed, the input, the expected value and the actual value. Compute the expected value from the input and the formula of the specification, without calling a helper of the product code.
- **What it misses.** An error where the total is right and only the receiving side is wrong, a unit-price constant taken from the code, SQL hidden behind a mock. So the fixed-example tests are not deleted.

## After adding a prohibition rule

The implementer before review, and the reviewer in review, try these by actually writing the code.

- Other entry points of what was blocked. Use another export that does the same, a sub-path of the package, another global with the same function, and run lint. A rule that blocked only the global `fetch` got `XMLHttpRequest` and `EventSource` added in the next commit of the same PR.
- Normal code that must not be blocked still passes. The regular expression of a directory-boundary rule once blocked normal paths under the same folder. Try both a path to block and a normal path.
- For a glob that exempts test files, list what it really holds with `git ls-files '<glob>'` and see that no product code is among them.
- For a rule on a string pattern, try every spelling variant that repository uses.
- An exception for one file gets a test of the condition that makes the exception right. If the ground is that a certain import is present, add a test that the import is there.

## Handing it to a reviewer

The reviewer does not take the implementer's table and notes as grounds. It breaks the conditions itself, against the committed tests, on the premise that implementers tend to file a risky change under "protected by a test". Give each reviewer a folder of its own and these sentences:

- 「지금 HEAD 에서 직접 돌려 본 것만 적고, 돌린 명령을 같이 적는다.」 When one PR is reviewed several times, behavior seen in an earlier version gets written down again after it was fixed. Where a review result disagrees with the implementer's report or an earlier review, do not take it over: reproduce it and decide.
- 「임시 폴더에서 지울 때는 네가 만든 파일만 이름으로 지운다.」 A reviewer that deleted with a wildcard once removed other output in the same folder.
- 「재 보지 않은 위험을 결함이라고 쓰지 않고, 확인하지 못한 것은 확인하지 못했다고 적는다.」

When the logic changed in response to the review, it is reviewed again before it merges, by a new reviewer as "Evidence" in `SKILL.md` says.
