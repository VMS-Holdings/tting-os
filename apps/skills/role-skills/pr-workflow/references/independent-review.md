# Independent review

For a change you or the user wrote, before it goes up or after it was fixed. The review is done by a reviewer that does not know the implementation context, and what comes back is judged by checking its grounds yourself. Findings that someone else already produced (a bot, another reviewer) skip steps 1 to 3 and start at `references/finding-verdict.md`.

## 1. Pin the target

```bash
python3 scripts/review_gate.py pin                  # the working tree now: committed, uncommitted, new files
python3 scripts/review_gate.py pin --head <commit>  # a commit that is already up, such as the head of a PR
```

It prints JSON with `repo`, `branch`, `base`, `head`, `fingerprint`, `checkout`, `files` and `state`. When nothing changed it prints `바뀐 것이 없다. 리뷰를 맡기지 않는다` and exits 1: start no reviewer then.

- `state` is the folder that collects this repository's review results (`results/`) and dismissed findings (`dismissed.md`). It is created outside the repository, under `~/.code-review/`, so the working tree stays clean. The environment variable `CODE_REVIEW_STATE` moves it. Use the printed value; do not build the path by hand.
- `base` defaults to the point where the branch left the default branch. Where there is no such point the base is HEAD, and committed work drops out of the target: on the default branch itself once the commits are pushed (without a remote, as soon as they are made), and in a repository with no remote and no `main` or `master`. Give `--base <commit>` there.
- Until the review comes back, stop editing and do not switch branches. The reviewer keeps reading the files in that folder.
- `checkout` says whether the local files are the target. `match`: they are. `mismatch-local`: the target is a commit other than what is checked out, or the tree has uncommitted changes on top of it. `mismatch-absent`: the commit is not in the local repository. With anything but `match`, a reviewer that reads local files follows the code on the wrong version and reaches a wrong conclusion without noticing. The brief has one line for each value (`references/reviewer-brief.md`).
- To have a PR on another branch reviewed exactly, check that PR out in a separate worktree and run everything there. Do not switch the current working tree for a review: other work in the same repository breaks.
- Without the script, a fingerprint cannot be made by hand, so pin by commit. Commit what is to be reviewed, then take `head` from `git rev-parse HEAD` and `base` from `git merge-base <default branch> HEAD`. In the brief, delete the fingerprint line and the `fingerprint` key, and keep the (match) line only when `git status --short` prints nothing, the (mismatch-local) line otherwise. Use a result only while its `head` still equals `git rev-parse HEAD`. Say once that the target was pinned without a fingerprint.

## 2. Hand it to a reviewer

The reviewer has to be a fresh context that did not inherit the implementation conversation. A subagent that inherits the conversation as it is does not count as an independent reviewer.

| Hand over | Do not hand over |
|---|---|
| the repository path | the implementation conversation |
| the intent of the work and its acceptance criteria | the defects you suspect |
| the target values pinned in step 1 | the fix you have in mind |
| paths of the instruction files to read first | examples an earlier review pointed at, and the patches chosen for them |
| the instruction that the review is read-only | earlier conclusions such as 「테스트가 통과하니 맞다」 |
| the shape of the result | |
| the file of findings the user dismissed | |

What is in the right column carries the implementer's confirmation bias to the reviewer. Write the brief by filling the template in `references/reviewer-brief.md`.

- **The reviewer does not fix and does not post.** It returns only the result JSON; posting is done by the shell in step 6. A reviewer that was left to post once broke a PR body with wrong file-citation syntax.
- **A separate process cuts more.** If the reviewer can be started as its own process, turn off personal memory, personal instruction files, MCP and hooks, and let it read only the repository's instructions, so that personal working rules are not taken for review criteria. Allow read-only tools and put posting, commit and delete commands on a deny list. Started with its output forced to a JSON schema, its standard output is the result: save it to a file and feed it to step 3.
- **How many reviewers.** A small, cohesive change needs one. For a change that spans separate areas of behavior, use one reviewer that looks across the boundaries plus at most two area reviewers. Split areas by behavior and contract risk, and not so finely that nobody owns the interaction between them.
- **No independent reviewer available.** Report the missing gate and ask whether to continue.

### Findings the user dismissed

A finding the user decided not to fix goes into `dismissed.md` in the `state` folder before the next review starts. One line each: the date, the place, the finding, and after `기각 사유:` the reason for dismissing it.

```text
- [2026-03-04] `src/order/cancel.py:88` 환불 재시도에 상한이 없다. 기각 사유: 상위 큐가 3회로 막는다
```

The reviewer reads this file first in every round and does not raise those findings again. Without it the same finding comes back in every round. Old lines are never deleted.

## 3. Check the result before reading it

```bash
python3 scripts/review_gate.py check result.json    # pinned with --head? pass the same --head here
```

It compares the commit and fingerprint the review read with the current target and checks the shape of the result. A pass is one line:

```text
OK 검토 커밋 3f8d5e62a60c · P1 1건 P2 0건 P3 1건 · 확인한 경로 2개 · 검증하지 못한 가정 1개
```

Anything else is one or more `FAIL …` lines and exit code 1. A result with a `FAIL` is not used as evidence.

| `FAIL` says | Meaning | Do |
|---|---|---|
| `결과 파일을 읽지 못했다`, `결과가 JSON 이 아니다` | the review did not finish, failed, or mixed other text into the result | tell the reviewer to send the result |
| `리뷰가 본 커밋(…)과 지금 커밋(…)이 다르다` | the review read an old commit: it is stale | pin again and hand over again |
| `커밋은 같지만 리뷰를 맡긴 뒤 대상이 바뀌었다(지문이 다르다)` | files changed after the hand-over | pin again and hand over again. In a review that runs while work goes on, see `references/review-rounds.md` |
| `결과가 JSON 객체가 아니다`, `reviewed 에 head 와 fingerprint 가 없다`, `지적 N: …`, `… 가 목록이 아니다`, `decision 이 비었다` | the result has the wrong shape | the reviewer writes the result again |
| `지적이 없는데 확인한 경로(checked)도 없다` | "no findings" with nothing listed as checked | not a conclusion; the review is redone |

- A review that finished within a minute is a failure signal: a normal one takes minutes. Before trying to read it, see that the result file exists.
- A signal that the reviewer is done (the process exited, the subagent went idle) is not a result. If no result arrived, tell the reviewer to send it.
- Passing this check is necessary, not sufficient. The content is still judged in step 4.

## 4. Judge each finding

Read `references/finding-verdict.md` before judging. It holds the three axes, the handling for each priority, when "no findings" is accepted, and how a fix is chosen and applied.

## 5. After the fixes

When code changed, go back to step 1 and pin again. Repeating, the stopping rule and a review that keeps running while work goes on are in `references/review-rounds.md`.

## 6. Posting to the PR

Only when the user said to post.

```bash
python3 scripts/review_gate.py payload result.json > review.json
gh api repos/<owner>/<repo>/pulls/<number>/reviews -X POST --input review.json
```

`payload` turns the result into the JSON the GitHub review API takes (`event` is `COMMENT`). Findings with a `line` and `side` become inline comments, the rest go into the body, and tildes outside backticks are escaped. Do not write this JSON by hand.

- A 422 means an inline comment aimed at a line that is not in the diff. Build it again with `payload result.json --no-inline`, which puts every finding in the body.
- The post goes out with the permissions of the active `gh` account. In a setup with two accounts the review works and only the post fails: check `gh auth status`.

## 7. Report

Put the `OK` line of the check first: it carries the reviewed commit and the counts. The rest follows "Report" in `references/finding-verdict.md`. With no findings, finish in one line that gives the number of paths checked.
