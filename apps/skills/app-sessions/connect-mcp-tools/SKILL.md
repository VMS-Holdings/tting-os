---
name: connect-mcp-tools
description: Tool descriptions for the external-agent MCP (`/mcp/connect`). MCP clients outside the app, such as Claude Code · Claude Desktop, read and drive tting-task-manager tasks · chats · Runs. The tools for the other data are in `shared-mcp-tools` and the tool files of the app MCP.
---
# External agent tools

tting-task-manager is a work app running on this computer. Tasks are referenced as `#<id>`. States are `backlog` · `todo` · `in_progress` · `in_review` · `done` · `canceled`. Chats are referenced by session id, and handed-off work (Run) by Run id. A Run is an execution in which an agent inside the app handles one task on your behalf.

## guide
tting-task-manager is the user's work app on this computer. The user set its language to {{language}}. Write everything you save in it with these tools (task titles and text, comments, reports, notes, messages to its chats) in that language, whatever language these descriptions or your sources are in, unless the user asks for another one.

## list_tasks
Shows the task list, most recently changed first. Can filter by state · topic · search terms.

## list_tasks.args.workspace
Workspace name (`list_workspaces`). Empty means the first workspace.

## list_tasks.args.project
Only this project (`list_workspaces`).

## list_tasks.args.kind
`task` (default) or `note` (memos).

## list_tasks.args.status
One state (`backlog` · `todo` · `in_progress` · `in_review` · `done` · `canceled`), `open` for all open ones, empty for all.

## list_tasks.args.topic
Topic filter (tag or topic).

## list_tasks.args.q
Words contained in the title·body.

## list_tasks.args.limit
Maximum count (default 30, max 100).

## get_task
Shows one task in detail: body · state · references · comments (progress reports) · live Runs (`live_runs`) · past Runs · disposition decision. Before handing off a Run, first check `live_runs` for the same work.

## get_task.args.ref
Task reference (`#<id>`).

## get_today
Today's summary: counts of requests · checks · waiting, up to 20 tasks per status (Backlog/Todo/In progress/In review/Done), deferred tasks, and today's scrum post.

## get_today.args.workspace
Workspace name. Empty means the first workspace.

## create_task
Creates a new task. First check with `search_all` whether the same work already exists. Links in the title·body automatically become watch targets. Do not paste the user's words as the title: write a short title and a body yourself, because the app does not tidy tasks made with this tool.

## create_task.args.title
A short line that says what has to be done, written anew. Do not copy the user's sentence; keep names and identifiers as written. For a memo, the memo text itself.

## create_task.args.body
Details, for a task in this order and only the parts that have content: goal, what to do, done when, what is still to decide, references, and last what the user wrote, word for word. References are links or `#<id>` that a tool really returned, each with one line on why it matters. Do not add requirements the user did not state. Secrets are masked before saving.

## create_task.args.status
Initial state (default `todo`).

## create_task.args.priority
Priority `P0` ~ `P3` (optional).

## create_task.args.due
Due date `YYYY-MM-DD` (KST, optional).

## create_task.args.tags
Tag list (optional).

## create_task.args.kind
`task` (default) or `note` (memo).

## create_task.args.workspace
Workspace to create it in. Empty means the first workspace.

## create_task.args.project
Project in that workspace (`list_workspaces`). Empty means a task for the whole workspace.

## create_task.args.assignee
Handle of the person it is for (`list_people`). Empty means it is mine.

## update_task
Edits a task's title · body · priority · due date · tags · project · assignee. Only what you pass changes. Use `move_task` for state and `report_task(kind=done)` to finish.

## update_task.args.ref
Task reference (`#<id>`).

## update_task.args.title
New title.

## update_task.args.body
New body.

## update_task.args.priority
`P0` ~ `P3`. Empty string clears it.

## update_task.args.due
`YYYY-MM-DD`. Empty string clears it.

## update_task.args.tags
Full tag list (replaced entirely if given).

## update_task.args.project
Project to move it to (`list_workspaces`). Empty string makes it a task for the whole workspace.

## update_task.args.assignee
Handle of the person it is for. Empty string makes it mine.

## move_task
Moves a task to another column (state). To finish while notifying the external ticket, use `report_task(kind=done)`.

## move_task.args.ref
Task reference (`#<id>`).

## move_task.args.status
State to move to.

## decide_task
Decides a task's disposition: `tomorrow` (again tomorrow) · `date` (defer until that date, needs `until`) · `today` (make it today's task) · `ignore` (won't do). Undo it with `manage_task(action=undo)`.

## decide_task.args.ref
Task reference (`#<id>`).

## decide_task.args.action
One decision.

## decide_task.args.until
For `date`, the date to look again `YYYY-MM-DD`.

## decide_task.args.reason
Reason (optional, kept in the record).

## report_task
Reports progress on a task. It is left as a comment, and if a ticket is linked, a comment also goes to that ticket. `progress` moves Backlog/Todo to In progress, `blocked` marks it blocked and notifies me, `done` finishes the task.

## report_task.args.ref
Task reference (`#<id>`).

## report_task.args.kind
`progress` · `blocked` · `done`.

## report_task.args.text
Report content (one or two sentences, with a result link if there is one).

## search_all
Searches tasks · Runs · chats · date records · memos · Note pages at once. `{ref, title, snippet, route}` per section.

## search_all.args.q
Search terms.

## search_all.args.sections
Only these sections: `tasks` · `runs` · `chats` · `days` · `memos` · `pages` (Note pages). Empty means all.

## search_all.args.limit
Maximum count per section.

## list_models
List of models selectable for chats (`chat_models`), the efforts each Claude model takes (`model_efforts`) and default models per role. `model` of `create_chat` and `start_run` is chosen from this list; a Claude model can end with one of its efforts (`claude-opus-5-5-high`).

## list_chats
Shows chat rooms, most recent first. Each room comes with whether it is running (`running` · `busy`) and pending approval requests. `topics` are the names that group chats without a task; `topic_id` of a chat points to one, and `parent_session_id` to the chat that delegated it.

## list_chats.args.task
Only rooms attached to this task (`#<id>`).

## list_chats.args.date
Only rooms of this date (`YYYY-MM-DD`).

## list_chats.args.kind
`app` (default, chats opened by a person) · `run` (Run sessions) · `all`.

## list_chats.args.limit
Maximum count (default 30, max 100).

## get_chat
Shows one chat room and its messages (the most recent `limit`, in time order). To see earlier ones, pass the returned `next_before_seq` as `before_seq`.

## get_chat.args.session
Chat session id.

## get_chat.args.before_seq
Only messages before this sequence number.

## get_chat.args.limit
Maximum number of messages (default 30, max 100).

## edit_chat
Changes a chat room, or a topic that groups chats. `set_done`: moves it to the Done group, or back with `done: false`. `set_model`: answers with another model from now on. `set_topic`: moves it into a topic, or out of its topic when `topic` is empty. `resume`: continues an answer that was cut off (`interrupted_at` is set). `leave_interrupted`: keeps the cut-off answer as it is. `delete`: deletes the chat, the work it delegated and their attachments; it cannot be undone, so do it only when the user asked for it. `create_topic` · `rename_topic` · `delete_topic`: a deleted topic keeps its chats.

## edit_chat.args.session
Chat session id. Not needed for the topic actions.

## edit_chat.args.action
`set_done` · `set_model` · `set_topic` · `resume` · `leave_interrupted` · `delete` · `create_topic` · `rename_topic` · `delete_topic`.

## edit_chat.args.done
With `set_done` (default true).

## edit_chat.args.model
With `set_model`: a model from `list_models`. A chat that has started can only switch to a model of the same engine.

## edit_chat.args.topic
A topic id from `list_chats`, with `set_topic` (empty takes the chat out of its topic), `rename_topic` and `delete_topic`.

## edit_chat.args.title
With `create_topic` and `rename_topic`: the name of the topic.

## edit_chat.args.workspace
With `create_topic`: the workspace it belongs to. Empty means the first workspace.

## create_chat
Creates a chat room. Given a task, returns that task's chat room (one per task), or the existing one if it already exists.

## create_chat.args.task
Task to attach (`#<id>`, optional).

## create_chat.args.model
Model (one of `chat_models` from `list_models`). Empty means the default chat model.

## create_chat.args.title
Room title (optional; if empty, set from the first message).

## create_chat.args.workspace
Workspace of a chat without a task. Empty means the first workspace.

## create_chat.args.topic
Topic of a chat without a task: a topic id from `list_chats`.

## send_chat_message
Sends a message to a chat room and, by default, waits until that turn's answer finishes and returns the answer text (`reply`). `state` is `done` · `approval` (waiting for tool approval) · `error` · `running` (did not finish within the time limit; use `get_chat` later) · `sent` (did not wait).

## send_chat_message.args.session
Chat session id.

## send_chat_message.args.text
Message to send.

## send_chat_message.args.wait
Whether to wait for the answer (default true).

## send_chat_message.args.timeout_secs
Maximum seconds to wait (default 120, max 600).

## stop_chat
Stops the response running in a chat room.

## stop_chat.args.session
Chat session id.

## list_approvals
Approval requests from chats or Runs waiting to use a tool. If no room is given, collects from all running sessions.

## list_approvals.args.session
Only this chat session (optional).

## answer_approval
Answers one approval request. Look at what it intends to do (`tool` · `input`) and allow only when it is within the scope the user delegated.

## answer_approval.args.session
Session id the request came from (for a Run, that Run's session id).

## answer_approval.args.request_id
Approval request id.

## answer_approval.args.allow
true to allow, false to deny.

## list_runs
Shows the Run list, most recent first.

## list_runs.args.task
Only Runs of this task (`#<id>`).

## list_runs.args.state
One state (`queued` · `planning` · `working` · `waiting` · `done` · `stopped` · `failed`) or `live` for all live ones.

## list_runs.args.limit
Maximum count (default 30, max 100).

## get_run
Shows one Run's state · plan · result and session messages (the most recent `limit`). `busy` means whether it is responding now.

## get_run.args.run
Run id.

## get_run.args.limit
Maximum number of messages (default 30, max 100).

## start_run
Hands a Run to a task. It enters the queue and starts right away. If a Run with the same spec is live it is rejected, so continue talking to that Run with `reply_run`.

## start_run.args.task
Task reference (`#<id>`).

## start_run.args.note
Full work spec: what · where · done state.

## start_run.args.role
Role (optional): `developer` · `designer` · `planner` · `manager` · `ai` · `marketing` · `sales` · `hr` · `learning` · `legal` · `life`, or a role the user made in Settings → Skills. A role that is turned off is refused, and the error lists the ones you can choose.

## start_run.args.model
Model (optional; empty means the default Run model).

## reply_run
Answers a Run or gives it further instructions. A waiting Run starts running again.

## reply_run.args.run
Run id.

## reply_run.args.text
Message to send.

## stop_run
Stops a Run. The task returns to its state before the Run.

## stop_run.args.run
Run id.

## restart_run
Restarts a stopped, failed, or finished Run (same task · same spec).

## restart_run.args.run
Run id.

## accept_run
Accepts the draft of a waiting (`waiting`) Run and finishes it.

## accept_run.args.run
Run id.

## discard_run
Discards a Run's result and stops it.

## discard_run.args.run
Run id.
