# Repeating a review

## One round

This is what follows after the result was checked and the findings were judged.

1. Keep a short note per round: round number, reviewed commit, the `P1`, `P2` and `P3` findings with their attribution and fix scope, the class of each defect, the user's decisions, the planned batch of fixes.
2. Finish every `P1` fix of the round and every `P2` fix the user chose, verify them, then push once. A push per finding reruns CI and review each time.
3. Before asking an automated reviewer again, have a new independent reviewer go over the affected behavior flows and the whole class of each defect. Do not tell it the examples the bot pointed at or the patches chosen.
4. See whether a review of the same commit is already running or requested, and request once, when nothing more will be pushed in the round. Do not request on every push. If a review failed or never started, diagnose its state before requesting again.

Automated PR review is not a way to have the design polished for you.

## When to stop

- Stop when the latest target has no `P1`, every `P2` carries the user's decision, and the `P2` fixes that were chosen are done. Do not reopen for a deferred `P2` or a `P3` unless the user asks.
- Do not skip or downgrade a `P1` that has grounds in order to save rounds. There is no cap on the number of rounds; aim for few, well-prepared ones.
- When `P1` findings come in two rounds in a row, stop repeating narrow fixes and reviews. Read the whole impact path without changing anything: callers, variants, failure boundaries, observability and metadata, tests, documents. Choose the smallest complete fix inside the original scope. No review is requested until this sweep, the batch fix and its verification are done.
- That sweep is no permission to widen the scope. Bundle only the fixes the original request and its verification need, and write unrelated or structural concerns down as follow-up work. If correctness needs a larger change, ask the user before widening.

## A new reviewer or the same one

| Situation | Reviewer | Hand over |
|---|---|---|
| a review before posting; a review again after a fix | new | the whole brief. Not the earlier findings, not the fixes chosen |
| the next round of a review that keeps running while work goes on | the one kept alive | only the new target values and where to write the result. It does not read the brief again |
| the reviewer that was kept alive is gone (the session changed) | new | the brief and the two latest results: its memory, handed over as files |
| the branch changed, it keeps flagging what is already fixed, or the user asked for a new one | new | the brief only. The point is to cut the context, so no earlier results |

A reviewer that is kept alive remembers the repository's instructions, the callers it already mapped and what it said, so it is fast and does not repeat itself. It also flags from memory code that is gone. That is why it reads the files again in every round (the addition for a standing reviewer in `references/reviewer-brief.md`).

A finding the user decided not to fix is written to `dismissed.md` in the `state` folder before the next round, or it comes back every round (`references/independent-review.md`, "Findings the user dismissed").

## A review that keeps running while work goes on

To have a review run whenever the changes pause, run a watcher with the recurring-run mechanism of the harness, and keep the reviewer alive as in the table above.

The watcher:

- **Scope.** It watches the diff against the base: commits, the working tree and new files. That is the target of `review_gate.py pin`, and a changed `fingerprint` means there is a change. This way a commit in the middle of the work does not make the target disappear. Where the base falls back to HEAD (`references/independent-review.md`, step 1), it would: pass `--base`.
- **It runs after the changes pause.** Look every 5 seconds and start a review when nothing changed for 20 seconds. Not running the moment a file is saved is normal.
- **No new review while one is running.** Keep a lock file and release it also when the review fails. A lock older than 30 minutes is void.
- **One watcher per repository.** A second one steps back when one is already there.
- **Turning it off.** See in the process list that the watcher process is dead. One that was believed to be off once kept running.
- **Leave out noise, not dependency lock files.** `.DS_Store` and log files may be left out. Leaving out a lock file lets an unintended new dependency slip past review.
- **The state folder path is not built by hand.** A hash of the path is appended to tell apart repositories with the same name (worktrees, clones). Use the `state` value `pin` printed.
- **Keep only the 50 latest results** in `results/` of the `state` folder.

The side that receives the reviews:

- The watcher's "something changed" signal is not the user speaking. Do not treat it as an answer from the user.
- The main session does not read the diff and review it. It hands the target to the reviewer.
- The user goes on editing while a review runs. When `check` reports a different fingerprint, the result did not see the changes made in between. This is the one case where such a result is still read: announce a `P1` only after seeing that it is still there in the current file.
- Quiet is the default. Speak up only when there is at least one `P1`, cut down to `file:line`, what breaks, and when. For `P2` and `P3` give the titles only. With no findings, one line. Frequent notices stop being read.
- A reviewer that changed code is an incident. Tell the user at once and go over the brief.
