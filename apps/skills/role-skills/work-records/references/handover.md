# Handover document: stages, resuming, closing

Records become evidence cards, cards become project stories and an outline, and the document is written from the outline. The result is good when the successor can start work the next day without opening the original records.

## Inputs

- The person: name, role, team. The period: first day and last working day.
- Sources, connected or pasted by the user: messenger, documents, meeting notes, issues, code repositories, local AI coding session logs, calendar.
- The successor, per project if they differ.
- Channels and documents to leave out, and private channels to include.
- Where to export. Without a destination, the draft files are the result.

A connected source with no activity by the person inside the period is not read. Before starting, tell the user in two or three sentences what will be read, how private content is filtered and where the results are kept. Two weeks of records take about 45 minutes to two hours.

## Stages

Every stage leaves files in the run folder: `~/.handover/<today's date>` unless the user names one. When the run folder already exists, go down the table and resume at the first stage whose file is missing. Read a stage's file when entering the stage.

| Stage | Work | Done when | Read |
|---|---|---|---|
| 1 | Settle the person, team, role, period, sources and successor | `profile.json` exists | `references/handover-roles.md` |
| 2 | Collect fragments from each source | each source has `raw/<source>.jsonl`, and its `raw/<source>.progress.json` has reached the end of the period | `references/handover-sources.md` |
| 3 | Mask secrets and split into batches | `batches/manifest.json` exists | `references/handover-cards.md` |
| 4 | Classify fragments and write evidence cards | every batch has `cards/<batch>.stats.json` | `references/handover-cards.md` |
| 5 | The person picks among the ambiguous fragments | `review/included.cards.jsonl` exists | `references/handover-cards.md` |
| 6 | Count, then write project stories and the outline | `index/overview.json`, `synthesis/names.md` and `synthesis/outline.md` exist | `references/handover-synthesis.md` |
| 7 | Fix the question list, then write the draft | `interview/qa.md` and every document file in `draft/` exist | `references/handover-interview.md`, `references/handover-document.md` |
| 8 | Ask the person and work the answers in | `interview/qa.md` holds the answers | `references/handover-interview.md` |
| 9 | Collect and check the lines that mention people | `review/people.md` exists | `references/handover-document.md` |
| 10 | Export, read back, compare with the draft | every page in `publish/pages.json` has `verified: true` | `references/handover-document.md` |

- A stopped stage 2 continues only the sources whose `progress.json` has not reached the end of the period. Stage 4 redoes only the batches without `stats.json`. Stage 10 redoes only the pages without `verified: true`.
- `stats.json` is written last, when the whole batch is processed. A batch with a cards file but no `stats.json` is unfinished and is processed again. A batch whose `stats.json` does not add up (`references/handover-cards.md`) is counted again.
- Stage 3 starts when all collecting is finished, because batch numbers follow from what was collected. If anything is collected again after cards exist, delete the batches and the cards and redo from stage 3: with the old `batches/manifest.json` in place the new fragments never reach a batch.
- Roles differ in what counts as an achievement, what the handover has to contain and which sources weigh most. At stages 4, 6, 7 and 8 also read the person's role in `references/handover-roles.md`.

## Rules for a handover

- **Who did it.** Every card has `actor`: `me` when the person did it, `team` when the team or someone else did. A `team` card explains the team's goals and what the person's work meant; it is not moved into achievements. Inside one meeting note or thread, only the agenda items the person wrote, what the person said and what the person was assigned are `me`.
- **Gaps.** A card field the record does not support is an empty string. A sentence goes into the document only when a card supports it. What has to be checked is marked 「본인 확인 필요」. Where the record has no number for a result, write 「수치로 확인한 결과는 없다」 ("no result was confirmed with a number").
- **Raw text stays in files.** Collected text and card contents are not brought into the conversation: report counts, the outline and file paths. Work records are mixed with private talk and other people's affairs, and unfiltered text that has appeared in the conversation cannot be withdrawn. When the user asks to see raw text in the conversation, give the file paths and the counts instead, and say why in one sentence.
- **Dropped content.** A fragment classified as private, HR-sensitive or noise leaves a count and no content, in any file.
- **Secrets.** Secret values are handled only masked: mask before classifying, and do not restore or guess a masked value. No secret value goes into a card or the document. A secret posted in a conversation can be read by everyone there: tell the user where it was posted, without the value, so that the post can be deleted and the secret replaced.

## Handing work to subagents

Collecting (one per source), writing cards (several batches), project stories and project specs (one per project) and exporting can be handed out.

- Give each one the run folder, the files to process, the person's name, role and team, and the paths of what to read: the reference for its stage, and with it `SKILL.md` and this file, which hold the rules every stage follows.
- Take back counts and reasons for skipping, and nothing else: no raw text and no card contents in the reply.
- Each writes only its own files, because several agents editing one file overwrite each other. None rewrites a card another agent wrote.

## Running without check-ins

When the user asks for a run without check-ins, use these values wherever a question would be asked. A run that is resumed also continues without asking.

| Question | Value used |
|---|---|
| The period is unknown | from today back one year |
| The successor | 「이어받을 사람 미정」 ("successor not decided") |
| Exclusions and private channels | nothing excluded; private channels are not read |
| Ambiguous fragments | all left out |
| Check of the outline | go on as it is |
| Questions for the person | not asked. Keep the question list and the 「본인 확인 필요」 marks, and write the number of unanswered questions and the location of `interview/qa.md` at the top of the `한눈에 보기` page |
| Lines that mention people | delete sentences that evaluate another person or reveal personal circumstances, and unify the spelling of names |
| No export destination is found | make it a draft only the person can see |

## Closing message

At the end of a run:

- Where the document is, which sources were read and how many cards came out, how many fragments were filtered out, how many questions are unanswered.
- The run folder still holds the raw work records. It can be deleted, or kept for a later rerun. Intermediate files made while collecting, and large tool responses saved outside the run folder, are raw records too: say that these can be deleted as well.
