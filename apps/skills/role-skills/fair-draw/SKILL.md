---
name: fair-draw
description: Picks winners, an order or teams with a script's random numbers instead of a person's or a model's choice, and keeps a record with a fingerprint of the candidate list. Use it for draws, extra winners, replacing one winner, and checking later that a result came from the given list. Not for A/B group assignment, writing draw programs, or choosing by criteria.
---

# Fair draw

A name that a model picks "at random" used no random number, and nothing is left to check it against later. So `scripts/draw.py` makes every draw: winners, an order, groups, a replacement for one winner. The answer carries the script's output and adds no name of its own. Where nothing can be run, see "If nothing can be run here".

Write to the user in the language of the request, Korean by default. Field names, `error` values and file names stay as the script prints them.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- `scripts/draw.py` is your tool: run it yourself. What to do where nothing can be run is under "If nothing can be run here". Do not write as if the user had this skill's files.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## Who does what

| The requester (the user or the calling agent) decides or does | This skill does |
|---|---|
| Collecting the entrant list to the end | Checks the input, counts a repeated entry once, applies exclusions |
| Naming who cannot receive, such as the organizer or a bot | Draws without replacement from operating-system randomness |
| Writing and posting the announcement | Produces a record: draw ID, time, method, fingerprint of the candidate list |
| Choosing where the record file is kept | Draws an extra winner or a replacement without the earlier winners; checks a record against a list |

When the request also asks for an announcement, write it as ordinary work around the draw. Its names and counts come from the record.

## Input

- One candidate per line, written as a value only that person has: an account ID, an e-mail address, an entry number. With names alone, two people who share a name are merged into one candidate.
- The list holds candidates only. A header line left in it is counted as a candidate.
- Do not correct or remove entries on your own judgment. The script normalizes Unicode form and whitespace, counts a repeated entry once, and reports what it merged.
- If collecting the list failed partway (a lookup failed, a page is missing), do not draw. Report what is missing: a person who is not on the list had no chance, so the result would not be fair.
- The list stays on this machine. The script uses no network.

## Run

| Request | Command |
|---|---|
| Draw 3 from a list | `python3 scripts/draw.py --count 3 --file 후보.txt --out 기록.json` |
| The same, without the people who cannot receive | `python3 scripts/draw.py --count 3 --file 후보.txt --exclude-file 제외.txt --out 기록.json` |
| Put everyone in an order | `python3 scripts/draw.py --count all --file 후보.txt --out 순서.json` |
| One more winner, or a replacement for one | `python3 scripts/draw.py --count 1 --redraw 기록.json --out 기록2.json` |
| Check a record by itself | `python3 scripts/draw.py --check 기록.json` |
| Check a record against a list | `python3 scripts/draw.py --check 기록.json --file 후보.txt` |

`후보.txt` is the candidate list, `제외.txt` the exclusion list, `기록.json` a record, `순서.json` a record whose `winners` is the order.

- `scripts/draw.py` is relative to this skill's base directory. Run it from the user's working folder with the script's full path: the list and the record belong there, not in the skill folder.
- A person who cannot receive stays in the list and goes into `--exclude-file`. The record then shows how many were excluded.
- `--out` takes a new file name. If the file exists, the script stops without drawing, so an earlier record is never overwritten.
- For an order, use `winners` in the order printed. For groups, cut that order from the front by group size.

### If nothing can be run here

Names you choose yourself are not a draw, so do not present them as one, and do not describe a draw or a check by the script as done.

- Something rides on the result (a prize, money, a place someone could dispute): name no winner. Do everything else the request asks, and give the user one short command they can run anywhere, with their entries filled in, that draws with operating-system randomness and prints the result. If they are already working with this script's record files, give the `draw.py` command instead. Say what to keep: the list as drawn, the output, the time.
- Nothing rides on it (groups for a workshop, a speaking order among colleagues): give an arrangement now, say in one line that you arranged it by hand and that it is not a random draw, and add the same command for when a real draw is wanted.
- The checks of the input need no script: a header line, a repeated entry, two people who share a name, entries that differ only in letter case. Do them by reading, and ask, or state the assumption you used. A record can also be compared with a list by reading.

## Use the result

Exit code 0: the draw was made, and the script printed the record as JSON.

| Field | What to do |
|---|---|
| `winners` | The result. Do not change who is in it or the order. |
| `candidate_count`, `winner_count` | State them with the winners in an announcement. |
| `candidates_sha256` | Fingerprint of the candidate list; it does not depend on who won. Put it in the announcement, so that a list questioned later can be compared with the list of that day. |
| `duplicated` | Not empty: say these entries came in more than once and were counted once. |
| `excluded_not_found` | Not empty: say these names to exclude were not in the list, so nobody was excluded for them. |
| `saved_to` | `null`: no record file exists, and the printed JSON is the only record. Do not say it was saved. |

With `--out`, the file holds the whole record including the full candidate list (`candidates`), and the screen shows the record without `candidates`.

## When the script stops

Exit code 2: nothing was drawn, and the script printed `error` and `message`. Do not change a value and rerun silently: the result would come from a list or a number the user never agreed to. Tell the user why it stopped, and rerun the way they decide.

| `error` | Meaning | What to do |
|---|---|---|
| `invalid_input` | The list or the record could not be read, no list was given (no `--file`, and standard input is a terminal), or `--redraw` came with `--file` or `--exclude-file` | Check the path and the format |
| `invalid_count` | `--count` is neither an integer of 1 or more nor `all` | Confirm the number with the user |
| `similar_candidates` | Entries differ only in letter case, spacing, full-width or half-width form, or invisible characters, anywhere in the list and the exclusion file taken together. `similar` holds the groups | Ask whether each group is one person. One person: make the spelling the same in the list. Different people: add `--exact` |
| `no_candidates` | The list is empty, or nobody is left after exclusions | Tell the user there is nobody to draw from |
| `insufficient_candidates` | Fewer candidates than the number to draw | The user chooses between drawing everyone and lowering the number. For everyone, add `--allow-fewer` |
| `record_not_writable` | The `--out` file already exists or cannot be created | Give another file name. Do not delete the existing record |
| `record_mismatch` | The record given to `--redraw` is inconsistent in its candidates or winners | The record was altered. Do not continue from it; report it |

## Drawing again

- Do not draw again on your own. Run a new draw only when the user clearly asks for one. The same input gives a different result on every run, so each extra run is a choice among results.
- If an earlier record exists, show its result first: the winners as recorded.
- Do not pick or change a result to suit the mood or someone's circumstances: a result in a record stands as drawn. When the requester decides to drop a winner, the place is filled by a `--redraw`, not by a name you choose.
- A winner dropped for a reason (won last time, staff, cannot receive) means the reason removes everyone else it fits. Ask who else it covers before the replacement is drawn: removing another name after seeing the new result is choosing. `--redraw` leaves out the earlier winners only and takes no exclusion list, so when others have to go too, draw the replacement with `--file` on the list of that day, with the earlier winners and those people in `--exclude-file`.
- An extra winner, or a replacement for one winner, continues from the earlier record with `--redraw`. The script draws from that record's candidates minus all of its winners, so the other winners keep their places. The new record lists only the newly drawn names: the final list is the earlier winners without the replaced one, plus these.
- After several such draws, pass the latest record. Only that one has every earlier winner removed.
- With no earlier record and a list that had to be collected again, draw with `--file` and put the existing winners in `--exclude-file`. Say that this draw used a re-collected list.

## Checking a record

- Exit code 0: the record is consistent, and a list given with `--file` has the same candidates as the record. Exit code 1: one of the two fails; `problems` gives the reasons, and `only_in_list` and `only_in_record` hold the entries that differ.
- A draw that used an exclusion list is checked with the same `--exclude-file`. The candidates of a `--redraw` record already lack the earlier winners, so to compare it with the full list, pass those winners as the exclusion list, in one file with the first draw's exclusions if it had any.
- A record shows the candidate list and count at the time of the draw, and that the winners were on that list. It cannot show that the winners came from a random number, because running the same input again does not reproduce the result. When asked whether a draw was fair, claim no more than that.
- When the comparison shows that someone who should have been a candidate was not on the list, the draw among the others stands as recorded, and that person had no chance. Say both. What they are offered is the organizer's decision. One remedy that keeps the announced winners is a separate draw for that person at the odds they would have had (winners ÷ candidates with them included): one number drawn from 1 to that candidate count, a win if it is no higher than the number of winners, with the rule announced before the draw.
