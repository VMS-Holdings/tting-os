# Freezing existing violations as counts

When a rule is switched on, existing violations are not fixed in one go. Write the present number of violations per file into a baseline file (JSON, committed to the repository) and let the check compare against it.

- An increase fails. A file that is not in the baseline has a ceiling of 0, so a violation in a new file is an increase.
- The failure message shows every violation of the file that grew, with line numbers, and says how to fix. A count cannot tell which one is new.
- Because counts are compared, an edit that shifts lines changes nothing. In exchange, fixing one violation and creating another in the same file passes.
- If the violations can be brought to 0 first, switch the rule on at 0 and keep no baseline file. A directory-boundary rule was switched on that way: every import that crossed was found and the shared code moved to a common directory.
- If the linter has its own feature for keeping old violations and reporting only new ones, use that first; look in its documentation and `--help`. Use the script below when it has none.

## Choose the mode

Which mode to use is the user's decision.

| | `ceiling` | `exact` |
|---|---|---|
| when the count went down | only tells | fails |
| lowering the baseline (prune) | only files this branch changed, only by what this branch removed | rewrites everything to the present counts |
| fits | a check where a file's count changes only when that file is edited (comment counts, a pattern searched inside the file) | lint rules that use type information, compiler errors |
| what remains | two PRs each spend the same headroom of the same file; after both merge, the default branch fails for an increase | two PRs each reduce the same file and pass; after both merge, the default branch fails for a decrease |

- With `exact`, the PR that reduces lowers the baseline with it, so there is no room to grow back.
- A check that uses type information changes the counts of files nobody touched: fix the exported type of one file and the count of every file importing it moves. "Lower only the files I changed" does not hold there, so use `exact`.
- Both remaining problems are stopped by the repository setting "Require branches to be up to date before merging": the second PR is checked again after rebasing. It makes merges wait longer, so switching it on is the user's decision.

## The script

`scripts/baseline.py` runs the linter itself, counts the violations per file in its output and compares with the baseline file. Copy it into the target repository and commit it, so the local check and CI call the same file. If CI has no Python, write the same rules again in the language of that repository.

```bash
python3 baseline.py init  <baseline file> --mode exact -- <linter command>            # once, at the start
python3 baseline.py check <baseline file> --hint "<how to fix>" -- <linter command>   # called by check and by CI
python3 baseline.py prune <baseline file> -- <linter command>                         # after reducing: lower the baseline
```

Exit code 0 is a pass, 1 a failure (it grew; `exact` and it shrank; the baseline would be emptied), 2 input it cannot use. The baseline file looks like `{"mode": "exact", "counts": {"src/a.ts": 3}}`.

- Call it from the folder the linter runs in. The linter's output has one violation per line, starting with `file:line` or `file(line,col)`; pick such a format in the linter's options. A linter that only writes JSON is turned into lines of the form `file:line: rule message` with `jq` and passed on standard input.
- Only standard output is read. A linter that writes violations to standard error is called as `-- sh -c '<linter command> 2>&1'`. Check once that the count `init` printed equals the count of running the linter directly.
- Lines that are identical to the character are counted once, for the case where one file belongs to several projects and the same error is printed twice. If one line can hold the same violation twice, use an output format that prints the column.
- The script runs the command after `--` itself so that it can tell when the linter died. An exit code outside `--ok` (default `0,1`) stops it without comparing. For a linter that ends with another code when it found violations, add that code to `--ok`, after checking in the linter's documentation that it is not also the code of a crash. With standard input the script cannot see the exit code, so confirm separately that the linter ran to the end.
- One baseline file per rule or error code, with the linter's options switching on that rule only. Mixed in one file, fixing one rule and breaking another gives the same total and passes.
- `--hint` holds the way to fix, for example 「값이 없을 수 있는 접근은 검사하고 던지거나 분기한다」.
- `init` refuses to write when the baseline file exists. Made again, it would take in every violation created since.
- `prune` refuses to write while any file has grown. That keeps prune from becoming the way new violations enter the baseline, and keeps the count of a moved file's old path from being deleted before the new path is written.
- Read the list of lowered files that `prune` prints. A file that does not parse because of a syntax error yields almost no violations, and its whole baseline goes down. If a file nobody fixed dropped a lot, check that the linter read it to the end. When everything would be removed, `prune` stops with `기준이 모두 지워진다`; `--allow-empty` overrides that after you checked.
- A baseline file that lists the same path twice is not read. A JSON parser would silently keep the later value.

## Prune in `ceiling` mode lowers only changed files

Rewriting everything to the present counts lets every file that grew, and every new file with violations, into the baseline without a failure. In `ceiling` mode it also breaks the default branch after two PRs that each passed:

1. PR A adds one violation to file X, which has headroom. X stays under its ceiling and A passes.
2. PR B reduces another file and prunes. The prune lowers X as well, to its count before A. B passes.
3. Once both are merged, X is above its ceiling and the default branch fails.

So the new ceiling of a changed file is `min(ceiling, count now + max(0, ceiling at the fork − count at the fork))`. Headroom that existed at the fork may be in use by another PR and stays; only what this PR removed comes off. The count at the fork is known only by checking that commit out into a temporary folder and running the linter there.

```bash
git fetch origin <default branch>
git worktree add --detach <temp dir> "$(git merge-base HEAD FETCH_HEAD)"
(cd <temp dir> && python3 <full path of baseline.py> count -- <linter command>) > <counts then>.json
python3 baseline.py prune <baseline file> --since FETCH_HEAD --then <counts then>.json -- <linter command>
git worktree remove <temp dir>
```

- The fork commit is taken from the `FETCH_HEAD` just fetched. `origin/<default branch>` may be stale or absent in a clone that fetches a single branch. In a shallow clone run `git fetch --unshallow origin` first.
- Changed files are the diff against the fork commit (commits and working tree) plus new files not yet tracked. A renamed file counts as changed under both its old and its new path.
- In a sub-package the paths have to be relative to that package to match the paths in the baseline file. Compared with paths from the repository root, nothing is lowered. The script reads with `git diff --relative` and `git show <commit>:./<path>`.
- A path that had a baseline line at the fork but no file gets no headroom. Taking its count then as 0 would hand the old ceiling to a new file created at the same path.
- Lines of files that are no longer on disk are removed. Lines of unchanged files stay as they are.

Two sentences go into the rules document and the review guide together:

- 「이 브랜치가 바꾸지 않은 파일의 기준은 손으로 내리지 않는다.」
- 「늘었다고 실패한 파일이 이 PR 의 diff 에 없으면 다른 PR 과 같은 여유분을 같이 썼거나 다른 PR 의 prune 과 엇갈린 것이다. 그 파일의 숫자를 지금 건수로 올린다. 숫자를 올리면서 PR 본문에 사유를 적지 않아도 되는 것은 이때뿐이다.」

## When a number goes up

In an ordinary PR a baseline number is not raised, and the repository keeps no command that raises it. These are the cases where a number moves up or across:

| Case | What to do | Reason in the PR body |
|---|---|---|
| the file that failed for an increase is not in this PR's diff (headroom shared with another PR, or crossed with another PR's prune) | raise that file's number to the present count | not needed; the only raise without one |
| a newer linter, compiler or type checker counts differently on the same code | prune does not take an increase in. Raise the number only in the PR that upgrades the version, or fix there: the user decides | the increase and what the new version newly catches |
| the rule flagged something wrongly, and inline disabling is off | freeze that rule for that file in the baseline | required |
| the comment-count ceiling, when a reason the code cannot tell has to be written | raise that file's number to the present count (`references/comments-to-tests.md`) | required |
| a file was moved, or part of its code was split out | see below | not needed: the count moves without going up, and the same diff lowers the old path by as much |

## Moving a file

The path is the key, so a moved file shows as a decrease on the old path and an increase on the new one. In the same commit, move the count in the baseline file from the old path to the new one; when only part of the code was split out, move only that part of the count. Then prune. A prune before the count is moved sees the new path as grown and fails without writing. Put this procedure into the failure message and the rules document in the same words.

## Just before the merge

A PR that introduces a baseline file, when the base has moved just before the merge: rebase, delete the baseline file, make it again with `init` and run the check again. A PR that froze existing violations once merged without being checked again after another PR had added a new file with the same violation, and lint broke on the default branch. A PR whose baseline file already existed only runs prune again.

## What this cannot block

A baseline file does not stop the following. Write them into the review guide so review looks for them.

- Fixing one violation and creating another of the same rule in the same file.
- Raising a number by editing the baseline file by hand; deleting a violation in one file, creating one in another and moving the number as if the file had moved. Sentence for the guide: 「기준 파일 diff 에서 숫자가 늘었거나 줄이 새로 생겼으면 파일을 옮긴 경우인지, 옛 경로가 같은 만큼 줄었는지 본다.」
- Changing the options of the check command, shrinking what it covers, switching a rule off or down in the configuration. Review these by the same standard.
- An inline comment that disables a check. When the linter's configuration makes inline directives ineffective, the only place left to bypass is the baseline file, and a bypass shows in the diff.
- A fix that only makes the error go away. In a sample of 20 out of 485 errors from a strict type option, 2 were places where the way of fixing changes behavior: where the code used to stop with an error on a missing value, a default or a skip lets a wrong value flow on without an error. Put 「값이 없을 수 있는 접근은 검사하고 던지거나 분기한다」 into the failure message and the rules document.
- A place where fixing as a newly switched-on rule asks breaks something else. Before fixing an existing violation, find out why the code is the way it is. Following a rule that says to pass the caught error on as the cause of the new one puts an authorization header into the log, in a place that dropped the original error on purpose to keep it out.
