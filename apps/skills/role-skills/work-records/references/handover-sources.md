# Handover stage 2: collecting fragments

A fragment is one continuous record: one thread, one document, one issue. Each source gets a file `raw/<source>.jsonl` with one fragment per line.

```json
{"id": "<재료>:<고유 값>", "source": "messenger", "project": "<채널이나 프로젝트 이름>", "ts": "2026-09-22", "ts_end": "2026-09-24", "url": "<원문 주소>", "text": "<원문>", "meta": {}}
```

`id` is `<source>:<unique value>`, `project` the channel or project name, `url` the address of the record, `text` the record's text.

## For every source

- A period longer than a month is read one month at a time. After each month, append to `raw/<source>.jsonl` and write the last finished month to `raw/<source>.progress.json`.
- Keep the person's own work apart from team context. Team context goes to `raw/<source>_context.jsonl`.
- Do not retype tool output into a file: long replies and code get shortened and bodies get summarised on the way. Save the tool's output straight to a file and build the fragments from that file.
- Intermediate files go in `raw/.<source>_work/` and are deleted when the source is finished. They hold raw text.
- Secrets in the text stay as they are at this stage; stage 3 masks them. Until then, show no fragment to anyone and put none in the conversation.
- Write dates in the time zone the person works in. A date a tool returns in UTC can be a day off.
- A source that is not read goes into `raw/skipped_sources.json` with the reason: 「쓰지 않음」 ("not used") when it is connected but has no activity in the period, 「연결 안 됨」 ("not connected") when no tool reaches it.
- Do not read handover documents written by an earlier run, which are the pages listed in another run folder's `publish/pages.json`. Otherwise the agent's own text comes back as evidence.

## Flags in `meta`

| Flag | Set when |
|---|---|
| `context: true` | the fragment was collected as team context |
| `mine: "<basis>"` | it is a team document or team meeting note, but the person wrote this record |
| `mine_unclear: true` | the text alone does not show whether the person wrote it |
| `private: true` | it comes from a private channel or a document in a personal area |
| `ai_summary: true` | it is a meeting note whose decisions and to-dos existed only in the AI summary |

`references/handover-cards.md` says what each flag does to a card.

## What to read and take from each source

| Source | Read | Used for | Easy to miss |
|---|---|---|---|
| Messenger | The person's posts with the whole thread each belongs to, and threads where the person was mentioned | Work done, decisions, collaboration. A thread where others ask and the person answers is evidence of the role held in the team | Bundle short posts of the same channel and day into one fragment. Leave out bot posts (leave notices, access requests) and chit-chat channels at this stage |
| Documents | Documents the person created or wrote content in | Reasons and deliberation left in plans, designs and work journals | "Document dates" below |
| Meeting notes | Notes in which the person wrote agenda items or content | Decisions and to-dos. The main evidence for the `생각과 고민` page | "Meeting notes" below |
| Issues | Issues assigned to the person and issues the person created, closed and open alike | Closed ones are achievements; open ones fill the 「진행 중인 일」 (work in progress) table | The date is the last update inside the period; the creation date goes into `meta.created`. Dated by creation, cards get dates from before the period. When a list query cuts descriptions short, read only the cut issues again. An issue the person created and someone else owns gets `meta.role: "creator"` |
| Code repositories | Change requests (PRs) the person opened, and those the person reviewed | What was built, help given to others, the number of reviews | "Code repositories" below |
| Local AI coding session logs | Prompts a human typed, and session titles | Hesitation, alternatives compared and judgements changed later are recorded here more than anywhere else. A command or request repeated across sessions is a candidate for an operating procedure | "Local AI coding session logs" below |
| Calendar | Recurring events within the next 3 months that the person organises | Regular meetings, on-call duty and reviews that need a new organiser once the person is gone | Keep title, cadence and number of attendees. No meeting links, no personal events |
| Design tool | Names of recent files the person created or edited, their page lists and last-modified dates, comments by the person | The file map, drafts in progress | Where recent files cannot be listed, treat the source as not read |
| Analytics tool | Name, description and last-modified date of dashboards and saved queries the person owns | The list of dashboards and queries | Query text is kept up to 500 characters |

`text` holds up to 6,000 characters for one messenger thread and 8,000 for one document. For an issue it holds the description up to 3,000 characters, plus the two or three latest comments at up to 600 each.

### Document dates

- A document created before the period and edited inside it is included, dated by the edit inside the period.
- A search by creation date also catches documents created in bulk later, such as a migrated journal, whose content lies outside the period. Where a property such as a journal date or meeting date exists, filter again by it and use it as the date.
- Personal work notes are strong evidence but hold personal memos too. Filter them by the same classes as every other fragment.
- A summary document created in bulk on one day, or marked as auto-generated, summarises change requests or issues and counts them twice. Check each item for a link to its original record, and make fragments only of items that have none.

### Meeting notes

- Transcripts, the AI summary attached to a meeting and sections appended automatically after it are left out. Keep the agenda, notes, decisions and to-dos that people wrote.
- When the human-written part is only a few links and the decisions and to-dos exist only in the AI summary, keep the decision and to-do lines of the summary and set `ai_summary: true`. Otherwise a team that records only through the meeting-notes feature loses all of its decisions.
- A search for "meetings I attended" misses recurring team meeting notes in which the person wrote agenda items without being registered as an attendee. Read the team's collection of meeting notes separately and sort it by "Did the person write it" below.

### Code repositories

- The person's own change requests are not counted again as reviewed by the person.
- A change request that only deploys is not counted as work of its own. Attach it to the evidence of the feature it deployed.

### Local AI coding session logs

- Read only what a human typed. Text a tool inserted into the user's turn and prompts a script inserted are left out and only counted. Subagent logs are part of the main session and are not read separately.
- A session kept open for long carries text from before the period. Filter by the timestamp of each message.
- Some tools delete session logs older than 30 days by default. Tell the person that a stretch without logs rests on the other sources alone.
- Automated runs: single-prompt sessions opened in the same folder within 10 seconds of the previous session, five or more in a row. Whatever the prompt length, they get no cards; count them in `raw/automation_stats.json`. The count is evidence of how the person worked and is not written as an achievement.

## Did the person write it

A team meeting note or team document is the person's own record when the person wrote it. Check in this order.

1. Where creator, editor or author properties can filter, filter by them. A document found only through "edited by" does not show which part was edited: it is the person's record only when at least one mark from step 2 is found in it.
2. Look for marks of the person in the body: a mention of the person, a name in front of an agenda item, an author column, content under a subheading that bears the person's name. Search for the real name and the display name.
3. An agenda item that mentions several people together is divided work; it is not counted as the person's item. A meeting note that only lists the person as an attendee, with nothing written by them, is team context.
4. For a record judged to be the person's, put mainly the person's part into `text` and keep other people's items only as far as needed to understand it. Write the basis of the judgement into `meta.mine`.
5. When the person's name appears but the text does not show whether the person wrote it or someone else noted down work given to the person, set `mine_unclear: true`. Do the same when several people share the name.

## Team context

Writing what the person's work meant inside the team takes the team's goals and major decisions. Collect only the following, lightly, and no more than 50 fragments per source.

- Team documents: roadmaps, goals, plans, design documents and retrospectives created or edited inside the period. Not the documents already collected as the person's records.
- Team meeting notes: meetings not collected as the person's records that hold a decision.
- Team channels: pinned posts and announcements, and threads with two or more replies. Of a thread the person took no part in, keep the first post and the last few replies.
- The team's project list with each project's description, state and owner. Where the person is the owner or holds issues, note it in `meta.my_role`.
