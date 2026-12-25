# Log repo: tidy

Every session reads README and board when it starts, so research left in place after the work is finished buries what matters now. Once a result has moved to where it belongs (code, a ticket, a shared document), the repo keeps the conclusion and the link to it. The original text stays in git and can be fetched at any time.

## Ask first, or do it now

Split the work this way even when the user only says "정리해 줘" and names no scope.

| Do | With | Why |
|---|---|---|
| Show a list and wait for confirmation | Deleting a file, shrinking a document to a stub, rewriting a whole document, splitting, merging or moving content across documents | Something the user decided could disappear |
| Act now and report afterwards | Shrinking finished items on the board and in the README to one line of conclusion, fixing broken references, correcting a frontmatter status | Nothing is lost, and git reverts it at once |

Show the list as a table (what, why, where the conclusion stays) and do only what was confirmed. If there is something to confirm, ask it in the same reply that reports what you already did.

A decision whose revisit date has passed is neither shrunk nor edited. Tell the user and review it together; what to record afterwards is under "Revisit conditions" in `references/logrepo-working.md`.

## When to tidy

- Right when something is finished: code merged, deployed and verified, a decision applied, a document sent out, work handed to another team. Saved up for later, tidying has to begin by working out again what was finished.
- Once, thoroughly, after a milestone such as a launch or a migration: first tag that point in git (for example `on-2026-11-03`), then rewrite README, board and the decision documents as of now. Anyone who wants that day's documents reads them at the tag. Tags are not deleted.
- When what every session reads has grown past the limits below. When `brief` reports a limit passed by more than 10%, propose tidying to the user once.

| Document | Limit | Past it |
|---|---|---|
| `board.md` | 10KB | Shrink finished items; move old entries of 「최근 결정」 into the decision documents |
| `README.md` | 30KB | Rewrite it as of now. The past stays in git and in the decision documents |
| README and board together | 40KB | The start of a session gets heavy. Shrink the larger one first |
| Any other document | 30KB | Name it in the README with 「필요할 때만 연다」 (open only when needed) so that sessions stop reading it every time, and shrink or split its finished parts |

Sizes are in bytes. A Hangul character takes 3 bytes, so 10KB is about 5,000 characters of Korean prose, or 7,000 to 8,000 characters of text mixed with links and paths. When the same content is spread over several documents, tidy whatever the size.

## Check

Run it when the user asks for a check, and before you start tidying. It changes nothing.

```sh
python3 scripts/logrepo.py check <repo path>
```

It looks at seven things: the size of README and board, documents over 30KB and whether the README mentions them, broken references, frontmatter, `living` documents not edited for more than 14 days, uncommitted changes, and decisions past their revisit date. It ends with a verdict:

| Verdict | Meaning |
|---|---|
| `아직 괜찮다` | README and board are within their limits |
| `곧 정리할 때다` | A limit is passed, by 10% or less |
| `정리할 때다` | A limit is passed by more than 10% |

Under the verdict come 「고칠 것」 (to fix: broken references, large documents the README does not mention, frontmatter) and 「볼 것」 (to look at: decisions past their revisit date). Do not paste the table to the user. Give the verdict and the two or three lines that stand out.

A repo can set its own limits and status values in the frontmatter of its README: `board_kb: 15`, `readme_kb: 30`, `doc_kb: 50`, `statuses: living current …`. `check` and `brief` read them. The default status values and what each means are under "Frontmatter" in `references/logrepo-working.md`.

## How to shrink

| What | How |
|---|---|
| A finished item (an issue, a task, an investigation) | Keep one line of result, the link (PR, ticket, document), the date and any follow-up. Delete the account of the investigation and of what was tried |
| A document that has served its purpose (a draft that was sent, a draft that became a ticket, review notes for a merged PR, a plan whose premise is gone) | Delete it. Record in the deletion index only where the conclusion is |
| Decision documents | Reduce them to a table with the rule in force for each number. Reversals and history are left to git, with one line of reason |
| README, board | Rewrite as of now. What was done when is in the git history and the decision documents |
| A board that is large but mostly still open work | There is nothing to shrink, so split it. The board keeps one line per item (name, owner, document); descriptions, evidence and conditions move to the section of the same name in `backlog.md` (frontmatter `living`, listed in the README as 「필요할 때만 연다」). This is a move, so nothing is lost. A finished item comes out of both |
| The same content in several places | Keep one master copy and replace the others with one line that points to it |

## What to leave so it can be found again

- A shrunk document gets `status: stub` and this as the first line of its body: `줄임 2026-12-01: 줄이기 전 원문은 git show <커밋 또는 태그>:<경로>`. Point at the tag made before a large tidy if there is one. A finished document that should stay as a record of its time gets `record` instead.
- A document replaced by a newer one gets `superseded_by: <new document>` in its frontmatter, so that the next session goes on to the new one.
- Deleted documents are listed in one deletion index for that day, `deleted-<date>.md`, as a table: path, what it was, why it was deleted, where the conclusion is. Its first line gives the way back: `git show <삭제 커밋>^:<경로>`.
- The commit message says what was shrunk, for example "결정 문서를 번호별 현행 규칙 표로 줄임 (104KB → 25KB)". The next session finds it in the history.

## Before you shrink

- Is it referenced? Change links to a deleted or moved document so they point at the new place (the master copy, the result link, the deletion index). After tidying, `python3 scripts/logrepo.py check <repo path> --links` has to report 0 broken references. To mention a deleted document, strike its path through (~~`<path>`~~) and point at the deletion index. The check skips struck-through text and the deletion index itself; counted, they would bury the references that are really broken.
- Is it the evidence for a number? A file that the results ledger or a presentation cites is not deleted. If it has to shrink, change the citing places first.
- Is another session editing it? A document with uncommitted changes is left alone. Note in the deletion index or on the board that it waits for the next tidy.
- Do the user's own words survive? A word-for-word quote that a decision rests on stays, in short form, in the decision table or the conclusion line. Without it the next session asks the same question again.

## When the work is over

1. Shrink the finished items and write a closing summary at the top of the README: the result, the main decisions, where the outputs are (links to code and documents), what is left and who takes it over.
2. Change the board to 「끝남」 (finished).
3. Commit. Do not delete the repo: it stays as a record. Whether to delete it is the user's decision.
4. If memory holds a pointer to the repo, change it to 「끝남」.
5. Change the state in the list of repos to 「끝남」 too, so that a finished repo does not match a new session's clues and get resumed by mistake.
