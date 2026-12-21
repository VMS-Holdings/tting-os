---
name: app-mcp-tools-tasks
description: Task tool descriptions for the app MCP (get_item · list_tasks · today · capture · update_item · decide · report · search).
---
# Task tools

Tasks are referenced as `#<id>`. States are `backlog` · `todo` · `in_progress` · `in_review` · `done` · `canceled`. Finishing (done) is done with `report(kind=done)`, so that the Linear comment·state and the DM to myself go out together.

## get_item
Shows one task in detail: body · state · references · comments · live Runs (`live_runs`) · past Runs · Watch · merged tasks · disposition decision. Before handing off work, first check `live_runs` for a Run on the same topic.

## get_item.args.ref
Task reference (`#<id>`).

## list_tasks
Shows the task list, most recently changed first. Can filter by state · topic · search terms.

## list_tasks.args.workspace
workspace name. Tasks exist per workspace. Empty means the first workspace.

## list_tasks.args.project
Only this project (`list_workspaces`).

## list_tasks.args.kind
`task` (default) or `note` (memos).

## list_tasks.args.status
One state (`backlog` · `todo` · `in_progress` · `in_review` · `done` · `canceled`), `open` for all open ones, empty for all.

## list_tasks.args.topic
Topic filter (tag or `meta.topic`).

## list_tasks.args.q
Words contained in the title·body.

## list_tasks.args.limit
Maximum count (default 30, max 100).

## today
Summarizes today: counts of requests · checks · waiting, up to 20 tasks per status (Backlog/Todo/In progress/In review/Done), and deferred (Waiting) tasks.

## today.args.workspace
workspace name. Empty means the first workspace.

## capture
Creates a new task or memo. Links in the title·body automatically become Watch targets. First check with `search` whether the same work already exists. Do not paste the user's words as the title: write a short title and a body yourself, because the app does not tidy tasks made with this tool.

## capture.args.title
A short line that says what has to be done, written anew. Do not copy the user's sentence; keep names and identifiers as written. For a memo, the memo text itself.

## capture.args.body
Details, for a task in this order and only the parts that have content: goal, what to do, done when, what is still to decide, references, and last what the user wrote, word for word. References are links or `#<id>` that a tool really returned, each with one line on why it matters. Do not add requirements the user did not state. Secrets are masked before saving.

## capture.args.kind
`task` (default) or `note` (memo).

## capture.args.priority
Priority `P0` ~ `P3` (optional).

## capture.args.due
Due date `YYYY-MM-DD` (KST, optional).

## capture.args.tags
Tag list (optional).

## capture.args.assignee
Handle of the person it is for (`list_people` in the memory tools). Empty means it is mine.

## capture.args.workspace
workspace to create in. Empty means the workspace of `context_ref`, or the first workspace if that is also missing.

## capture.args.project
Project in that workspace (`list_workspaces`). Empty means a task for the whole workspace.

## capture.args.context_ref
Task reference to attach the memo to (`#<id>`). Empty means a memo without context (inbox).

## update_item
Edits a task's title · body · priority · due date · tags · project · assignee · state. Only what you pass changes. Moving to done is not done here.

## update_item.args.ref
Task reference (`#<id>`).

## update_item.args.title
New title.

## update_item.args.body
New body (replaces the whole body).

## update_item.args.priority
`P0` ~ `P3`. Empty string clears it.

## update_item.args.due
`YYYY-MM-DD`. Empty string clears it.

## update_item.args.tags
Full tag list (replaces all).

## update_item.args.project
Project to move it to (`list_workspaces`). Empty string makes it a task for the whole workspace.

## update_item.args.assignee
Handle of the person it is for. Empty string makes it mine.

## update_item.args.status
State to move to (`backlog` · `todo` · `in_progress` · `in_review` · `canceled`). The disposition decision is cleared.

## decide
Records a task's disposition decision: `tomorrow` (defer to tomorrow) · `date` (defer until that date, needs until) · `today` (make it today's task) · `ignore` (hide from the board) · `done` (mark done only, no external output). Deferred tasks sit in Waiting and come back on that date. If the source state changes, the decision is invalidated automatically. The user can undo it on screen.

## decide.args.ref
Task reference (`#<id>`).

## decide.args.action
`tomorrow` · `date` · `today` · `ignore` · `done`.

## decide.args.until
For `date`, the date to defer until `YYYY-MM-DD` (after today).

## decide.args.reason
One-line reason for the decision (optional).

## report
Reports task progress. `progress` leaves a comment and moves the task to In progress. `blocked` marks it blocked and also sends me a DM. `done` finishes the task (same as Done in FinishAsk). If there is a linked Linear issue (`ticket_ref`), a comment goes out, and for `done` the issue moves to the done state. External outputs go out through the queue.

## report.args.ref
Task reference (`#<id>`).

## report.args.kind
`progress` · `blocked` · `done`.

## report.args.text
Report content. Short text for people to read (what was done · what remains · why blocked).

## search
Searches tasks · Runs · chats · journals · memos · Note pages at once. Returns a `{ref, title, snippet, route}` list per section (Note pages also carry `context`, the parent page titles). Knowledge is searched separately with the `knowledge` tool.

## search.args.q
Search terms.

## search.args.sections
Choose only these sections: `tasks` · `runs` · `chats` · `days` · `memos` · `pages`. Empty means all.

## search.args.limit
Maximum count per section (default 10, max 100).
