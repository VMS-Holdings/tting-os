# Local and CI run the same checks

One check command (called `check` below) runs lint, the type check and the tests in turn, and CI calls that command.

## Count the differences first

- Put the commands CI calls next to the commands called locally and write down every step that exists on one side only.
- Compare the number of test files on disk with the number the test runner actually runs. Ask the runner itself which files it runs. A judgment that imitated the runner's include and exclude rules disagreed with the runner.
- See whether local tests also run untracked copies inside the repository, such as worktree folders made by agents. In one repository local ran three times what CI ran (174 files against 58). Exclude those folders from the linter too.
- See whether test files and sub-packages get type-checked. A framework's build command may not report type errors in test files; in one repository 28 such errors had passed CI and piled up. Put the type-check command into `check` and into CI on its own.
- See whether the job that holds the check step is a required check. A job that is not required does not block the merge when it fails. The list of required checks can live in rulesets and in the older branch protection, so query both (commands below). If the job is missing from it, tell the user.
- See whether a local tool (mise, direnv and the like) puts environment variables in.

```bash
gh api repos/<owner>/<repo>/rules/branches/<default branch> --jq '.[] | select(.type == "required_status_checks") | .parameters.required_status_checks[].context'
gh api repos/<owner>/<repo>/branches/<default branch>/protection/required_status_checks --jq '.contexts[]'
```

## Run in an empty environment

A PR whose local `check` passed once failed 6 tests in CI. A local tool was putting application settings into the environment, and the implementer and the reviewer had both run there. Run the checks in the environment CI has, from the start.

- Only the environment variables CI sets.
- PATH holds the path where the runtime is really installed. Do not go through a version manager's shim or an exec wrapper: `mise exec` inside `env -i` brings the variables back.
- The shape is `BIN=<runtime install path>/bin; env -i PATH="$BIN:/usr/bin:/bin" HOME="$HOME" <check command>`. With mise the install path is `mise where <tool>@<version>`. Take the version from the repository's version file and the CI configuration.
- Install dependencies and build the same way. When the work goes to another agent, hand over the exact command fitted to that repository.
- Create a lock file with the runtime and package-manager versions CI uses. A lock file made with a newer version once failed to install on the older one in CI.

## How a check step gets bypassed

Keep a test that looks at two things: the checks `check` calls are the checks CI calls, and the check step sits where it really blocks the merge. A first version that compared only the set of check names let these bypasses through, one after another, in review. They were confirmed on GitHub Actions and npm.

| Bypass | Why it matters |
|---|---|
| `continue-on-error:` or `if:` on the check step or its job | the job succeeds although the check failed |
| the step moved into a job that is not a required check | a failure does not block the merge |
| `needs:` on the job | when the job it depends on fails this one is skipped, and a skipped required check may not block the merge |
| a quoted key (`"continue-on-error": true`), a key with a space (`if : false`) | they slip past a check that searches for the literal text |
| the shell changed through `shell:` or `defaults:` | `bash {0}` has no `-e`, so the step succeeds although a command failed |
| several commands in one step: a command after the check that swallows the failure, the check placed after `exit 0`, `set +e`, the check wrapped in `if` | the exit code of the check command does not become the result of the step |
| `working-directory:` on the check step | a script with the same name in another folder runs |
| `npm_config_script_shell` in `env:` (the upper-case spelling too), `script-shell` in `.npmrc` | scripts run in another shell. With `/usr/bin/true` as the shell, a script that does `exit 3` ends with 0 |
| several lines folded with `run: >` | the boundaries between commands cannot be read |
| checks inside `check` joined with `;` or a line break | `check` succeeds although an earlier check failed. Join with `&&` only |

So the check step sits in a job that is a required check, without a condition and without `working-directory:`, as one line that calls one check script. The test fails on any other shape, and the same sentence stands in its failure message and in the rules document.

Some bypasses this test cannot stop: a step before the check step that rewrites a script definition or a configuration file, or that writes to `$GITHUB_ENV` or `$GITHUB_PATH` and so changes the environment and PATH of later steps. What a shell command in an earlier step does cannot be decided by machine. Put this sentence into the review guide: 「워크플로 diff 에서 검사 단계 앞에 새 단계가 생겼거나 설치 단계가 바뀌었으면 검사 대상 파일, 환경변수, PATH 를 바꾸는지 본다」.

Every check that is written as a test, this one included, runs inside the test job. If the test job is not a required check, these checks fail and the PR merges anyway.

## Order of the PRs

1. Fix the errors the type check you are about to switch on already reports, usually in test files. Otherwise the next PR fails the moment the type check enters `check`. No product code changes here.
2. Create `check` and have CI call it. The same PR holds the runner setting that keeps copies of the repository out, the type check of test files and the comparison test above. Keep this PR small: review may turn up more bypasses of the comparison test.
3. If the linter's version has no feature for freezing existing violations, upgrade it. Compare the lint results before and after the switch down to rule, file, line and column: an upgrade drops or loosens rules without saying so.

## A PR stacked on another PR

- When CI runs only for PRs that target the default branch, a stacked PR gets no CI until its base becomes the default branch. Do not cite "CI passed" for it. Write the result of `check` run in an empty environment.
- Write the merge procedure into the body as it is: once the lower PR merges, change the base of the upper PR to the default branch, rebase onto the latest default branch, bring the baseline file in line, run the checks again, then merge. Written down, the person merging does not skip a step.
- A review of the lower PR does not stand in for a review of the upper PR.
- Start a PR that moves files after the other PRs editing the same files have merged. With both open, one side has to merge the move and the edits by hand when rebasing.
