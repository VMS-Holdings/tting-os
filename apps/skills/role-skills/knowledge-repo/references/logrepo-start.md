# Log repo: start of a session

At the start of a session the work either has a log repo, which you find and resume, or has none, in which case you propose one if the work looks long, then create it and link it.

## 1. Which repo belongs to this work

Do not guess.

1. The user named the work: that is the repo.
2. They did not: open the list of repos, which is the `README.md` of the folder that collects them (by default `~/decision-logs/README.md`). Look for the row whose 「이어진 작업」 (linked work) column holds a clue you have now: the branch name, the worktree name, a ticket number from the conversation. Go to that repo only when exactly one row matches. A row whose state is 「끝남」 (finished) is closed work and does not count as a match.
3. Several rows match, or the clue is weak: ask once.
4. Nothing matches: do nothing, unless the work looks long (see "Propose").

## 2. Resume

```sh
python3 scripts/logrepo.py brief <repo path>
```

It prints the commits made since this session's last commit (for a session with no commit yet, since `board.md` last changed), the board's next steps, the decisions whose revisit date has passed, and the uncommitted changes. Read the commits before the board: the board may be slightly out of date, and what another session did shows up in the commits first.

- If another session did work in between, say so at the top of your first reply, in three lines at most: group it by session, say what was finished, and name only the larger commits when there are many. If there was none, do not mention it.
- Read README, then board, and continue from the board's 「다음 할 일」 (next steps). Skip what the commits show as already done.
- Leave uncommitted changes alone. Another session may be in the middle of them.
- If the user's request points in another direction than the board, check with them briefly before starting.
- In a worktree of the code repository that has no link yet, run `link` (see "Link") and say so in one line. If the work goes on under a new branch or ticket, add it to 「이어진 작업」 in the README and to the repo's row in the list.
- For a decision past its revisit date, tell the user and review it together. Do not change it by yourself.
- If `brief` says the README or the board is more than 10% over its size limit, propose tidying once (`references/logrepo-tidy.md`).

Run `brief` again when you return to the work after a long pause in the same session, and after the conversation was compacted. What you read earlier may be gone.

## 3. Propose

When the work has no repo, propose one once, without being asked, on any of the signs below. A log repo is missed most when nobody expected the work to run long.

- A large piece of work is starting: a project, a migration, an investigation.
- A plan is being made that spans several days or several stages.
- A session was reopened for the same work and is looking for what an earlier session decided.
- The work will span sessions, and its decisions and reasons exist only in the conversation so far.

Propose in one sentence, for example "이 일은 며칠 걸릴 것 같은데, 결정 기록 저장소를 만들어서 할까요?" If the user declines, do not ask again in this session. If the work already has a repo, do not propose a new one: resume it.

Do not propose one for work that ends in a single session. Asking every time is a nuisance.

## 4. Create

Ask these three things in one message:

- What to call the work: the folder name (lower-case English letters and `-`, such as `checkout-revamp`) and the title for the README.
- Where to keep it. The default is `~/decision-logs/<folder name>/`. If the user already collects log repos in another folder, use that folder (`--root <folder>`).
- Whether you may commit each block of work in this repo without asking. The repo has no remote, so a commit goes nowhere. If yes, leave the README line about commits as it is. If no, change it to 「커밋하기 전에 확인받는다」.

Do not ask who edits the repo. Say it in one line when you create it: "이 저장소는 제가 고쳐요. 고칠 것이 있으면 말해 주세요. 코드 저장소는 지금처럼 확인받아요." If the user objects, change the README.

```sh
python3 scripts/logrepo.py new checkout-revamp --title "결제 화면 개편" --about "결제를 두 단계로 줄이는 일" --work "feature/checkout-2step"
```

The command creates:

- a git repository with no remote, with `notes/` and `refs/`;
- `README.md` and `board.md`, filled from the templates;
- the first commit;
- one row in the list of repos, where the next session looks up which repo its work belongs to;
- the `commit-msg` hook. Git records the same author for every session, so the `Session-Id` line that the hook adds is the only way to tell which session made a commit.

It stops with exit code 2 and the reason when the name has anything but lower-case English letters, digits and single `-` between them, when the folder already exists, when `<root>/README.md` exists but is not a list of repos, or when git's `user.name` or `user.email` is not set. When git's `core.hooksPath` is set it skips the hook and says so; then delete the `Session-Id` line from the README's operating rules.

After that:

1. Fill in the README: the description, the scope and 「이어진 작업」. Do not ask about the linked work: take it from the current branch name or from a ticket number that came up, and have the user confirm it. With no clue, leave it empty and add it when one appears.
2. Put on the board only what the user told you.
3. If the user names outside documents of the work (a planning document, a ticket), copy them into `refs/`. The rules for copies are in `references/logrepo-working.md`.
4. Commit, then link the repo (next section).
5. Tell the user in two or three lines where the repo is and how the next session will pick it up.

## 5. Link

- For work done in a code repository, run `python3 scripts/logrepo.py link <repo path> --into <worktree>` once per worktree (`--into` defaults to the current folder). It creates the symlink `.context/<folder name>` and, if that code repository does not ignore `.context/`, adds the entry to `info/exclude` in git's common folder, which is not committed and is shared by all worktrees. Change the code repository's `.gitignore` only if the user wants that.
- Do not make `.context` itself a symlink. The `.gitignore` entry `.context/` ends in `/`, so it ignores only a real folder, and a link shows up as a new file. `link` refuses to run in that case.
- In the agent's memory keep one pointer line and nothing more: "이 일은 <경로> 결정 기록 저장소에서 한다". Content copied into memory drifts away from the repo. Write the pointer into an instruction file that is committed to the code repository only if the user says so.
- An agent in a sandbox that cannot write outside its working folder can commit only when the folder that collects the repos is among its writable folders. If it is not, ask the user to add it, and do not change the permission settings yourself. Adding only the one repo's folder can leave its `.git` protected, and then commits fail.
- In an environment that cannot reach this machine's files, such as a web chat, the repo cannot be used. Say so and suggest continuing where the files are available.
