# Log repo: while working

## Where things go

| What | Where |
|---|---|
| Current state, next steps, open questions | `board.md` |
| A decision | One line under 「최근 결정」 (recent decisions) on the board: date · decision · reason · revisit condition, if there is one. When they pile up, `decisions/` |
| Research, meeting and analysis notes | `notes/`, in a file whose name shows the topic |
| Something the user said that a later decision will rest on | A short word-for-word quote with the date, in the document it belongs to. The record that the user decided it keeps the next session from asking again |

A decision line looks like this:

```
- 2026-11-03 · 배송비 기준을 주문 금액으로 바꾼다 · 무게 기준은 문의가 많다 · 다시 볼 날 2026-11-17
```

Write the conclusion first and keep the evidence short: the next session has to be able to go on from the conclusions alone. Inside a document, refer to another document as `.context/<folder name>/…`, which points at the same place from every worktree.

### Revisit conditions

When you can see what would reopen a decision ("실측이 나오면", "트래픽이 두 배가 되면"), write it next to the decision. If it can be a date, write it as `다시 볼 날 2026-11-17`, with the full date: `brief` and `check` match that wording and show the decisions whose date has passed. They read only the board and `decisions/`.

When the condition comes due, do not change the decision by yourself. Tell the user and review it together. If it changes, record a new decision and keep the old one, so that what changed and why stays on record. If it stands, move the date, or rewrite the mark as `다시 봄 <date>` to switch the reminder off.

## Commits

- Commit at each block of work: a question answered, a document finished, a decision made. The message says in one line what was done and why. A commit about a decision is easier to find later when its message starts with the decision number.
- Tag the points where the work changes phase (switching something on, a launch, a migration, a major decision), for example `on-2026-11-03`. A tag also serves as the reference point before a large tidy.
- After moving, renaming or deleting documents, run `python3 scripts/logrepo.py check <repo path> --links` before you commit. A move breaks references silently. The command exits with 1 if any reference is broken. It counts `.context/<folder name>/…` paths, relative markdown links to a `.md`, `.html`, `.sql`, `.sh`, `.py`, `.csv`, `.json` or `.txt` file (a link with a `#` part is not counted), and paths in backticks that start with one of the repo's top-level folders and end in `.md` or `.html`.

## When several sessions share the repo

A git repository has one index (the list of what the next commit will hold), and all sessions share it.

- Commit only your own files, by path: `git commit -m "…" -- <your files>`. For a new file, `git add` that one file first. A commit of the whole index takes along what another session staged.
- A path still commits the whole file. Before committing, run `git diff -- <your files>` and look for lines you did not change, which is common in a `board.md` that several sessions edit. If you find some, commit your hunks only: save `git diff -- <file>` as a patch, delete the hunks that are not yours, run `git apply --cached <patch>`, and commit without a path once `git diff --cached` shows nothing but your lines. When that cannot be done (your lines and theirs sit in one hunk, or the index already holds what another session staged), wait until that session has committed, or say in your commit message and to the user that its lines are included.
- Do not touch changes you did not make: another session is working on them. If they are in a file you need, do not overwrite it. Wait, or tell the user.
- Stopped by the lock file `.git/index.lock`: try again after a few seconds. If no git process is running and the file has been there for more than a minute, an interrupted command left it behind, and it blocks every session's commits: delete it and say that you did. When in doubt, ask instead of deleting.
- Take a sequence number (a decision number, for example) right before the commit, from the latest one in the repo. Numbers reserved in advance end up used twice. If numbers are not needed, name files by date and topic.
- Before a large change of structure (renaming a folder, moving many files, moving the repo), look at the uncommitted changes and at the `Session-Id` of recent commits. If a session is active, tell the user or ask. Keep content changes out of the commit that moves files, so that file history stays connected. Fix what points at the repo from outside as well: symlinks, the list of repos, the memory pointer.
- When you pass work to another session, above all one in another worktree or repository, give it the log repo's path. With a ticket number alone the receiver finds the repo late or not at all.
- A wrong commit: the `Session-Id` at the end of its message tells which session made it. If you can message that session, send it the hash, what is wrong and the evidence. If you cannot, give the user the hash and the `Session-Id`.

## Keep the board current

A session ends without warning, when its window closes or its conversation is compacted. Updates saved for the end do not get made.

- A commit that changes the next steps or the current state also updates the board. The next session starts there.
- Shrink a finished item (merged, deployed, sent out) on the spot to one line: the result, the link, the date, any follow-up.
- 「열린 질문」 (open questions) holds only what is not yet a question someone can be asked. Once you can say whom to ask what, move it to 「다음 할 일」: no session picks work up from the open questions. What has been decided, a decision to postpone included, moves to 「최근 결정」.
- Mark an item that waits for an answer with `(답 기다림: 누구, 물은 날)` (who was asked, and when), so that the next session does not ask again. Remove the mark when the answer arrives.
- When the user says to wrap up, bring the board up to date once and commit.

## Copies of outside documents (`refs/`)

A planning document, a chat thread, a sheet or a ticket is copied to markdown once and read from the copy afterwards. Fetching it every time is slow and costs tokens.

- Under the frontmatter `status: original`, write the link to the original, when it was collected and what was collected (which tab, which section).
- Do not edit a copy. To refresh it, replace the whole file and update the collection time; `git diff` then shows what changed.
- For a long original, keep the link and only the parts this work touches.
- Analysis and opinion go into `notes/`, not into the copy.
- Before an important judgment, look at the collection time. If the copy is old, ask the user whether to fetch it again.
- A copy that has served its purpose shrinks to a `stub` that keeps only the link.

## Frontmatter

Every `.md` file starts with frontmatter. A session decides from it whether to read the body, so finished records are not read to the end each time.

```
---
status: current
updated: 2026-11-06
summary: 배송비 기준을 주문 금액으로 바꾼 까닭과 실측. 결론은 7번 결정
superseded_by: decisions/007-shipping-fee.md
---
```

Add `summary` only once there are many documents, and `superseded_by` only when a newer document replaces this one.

| `status` | Meaning | The next session |
|---|---|---|
| `living` | The master copy that keeps being edited (README, board, decision table, results ledger) | relies on it |
| `current` | The conclusion still holds. Edited when new facts arrive | relies on it |
| `draft` | A draft that has not been sent | does not quote it as settled |
| `published` | The local master of something published. Edited whenever the published copy is | checks that it matches the published copy |
| `original` | A copy of an outside original (`refs/`) | looks at the collection time, since the original may have changed |
| `record` | A record of that moment | confirms it against a decision or the code before relying on it |
| `stub` | The body was removed. The first body line says where the original is in git | fetches the original only when needed |

- `updated` is the day the body last changed. Change it too when the status moves to `record` or `stub` at the end of the work.
- `python3 scripts/logrepo.py list <repo path> living current` lists only the documents in use, one per line: status, updated, path, summary.

## Adding structure

Add a folder when its sign appears, and add one line to 「구조」 (structure) in the README each time: the next session has to learn what is where from the README alone.

| Sign | Add | Rule that comes with it |
|---|---|---|
| Decisions pile up and the board grows long | `decisions/` | One file or one table row per decision, numbered, with its revisit condition if it has one. A reversed decision is not deleted: mark it 「번복됨 → N번」 |
| Query results, queries or scripts appear | `data/`, `scripts/` | A number in a document points at its evidence file here. Keep the query too, so it can be run again |
| The same number is used in several documents and presentations | One ledger in `results/` | A number goes into the ledger first, and documents take it from there. The ledger also lists where each number is used, so a change shows at once what to update |
| A write-up for other people appears | `share/` | Only the master copies meant to go out. Rough notes stay out |
| A presentation is being made | `presentation/` | The outline (markdown) and the output together. Numbers come from the `results/` ledger |
| There are too many notes to find one | Sub-folders by topic, or an index in the README | |
| A file name no longer tells what the document is | A `summary` line in the frontmatter | Start with documents you write or edit: what the document is and what it concludes. Filling it in for all existing documents is a tidying job, done from a list the user has seen |
| Finished content hides current content | Shrink or delete it | `references/logrepo-tidy.md` |

Folder names are lower-case English. Documents may be written in Korean.

## Handing the repo to another person

This is rare. When it has to happen, the whole repo loses less than a one-page summary.

- Bring the board up to the moment of the hand-over: current state, remaining work, what to watch out for, and what is already decided and should not be asked again.
- Look through the repo for sensitive content (passwords, tokens, personal data, notes the receiver should not see). If you find any, ask the user first. The user chooses how it is handed over; it is not uploaded anywhere public.
- Shrunk and deleted originals travel along in the git history. If anything sensitive was ever committed, the user decides whether to hand over a fresh repo made from the current state only.
