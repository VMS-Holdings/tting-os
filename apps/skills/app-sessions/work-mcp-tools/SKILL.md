---
name: work-mcp-tools
description: Descriptions of the 9 Work Delegation MCP tools (`/mcp/work`, also exposed on `/mcp`). External agents view and drive tting-task-manager Runs·Chats·Tasks and carry Claude sessions over to Antigravity.
---
# Work Delegation tools

Tools other than `work_call` also exist as RPC `work.<name>` · CLI `tting-task-manager work ...`.

## work_overview
One-shot snapshot: system models · running engine processes · live Runs · recent chat rooms · open tasks.

## work_inspect
Shows one of task (`#id`) · Run id · chat session id in detail (including messages). Given `trace`, also attaches the details of that tool step.

## work_inspect.args.target
`#<task_id>` · Run id · session id.

## work_inspect.args.trace
Tool step id to expand (optional).

## work_inspect.args.limit
Maximum number of messages.

## work_trace
Details of one Claude tool step (diff capped at 400 lines · command and output · MCP input and result). Secrets are masked.

## work_trace.args.session
Chat session id.

## work_trace.args.tool_id
Tool step id (`toolu_...`).

## work_engine
Gets or changes the system Run model (`models.run`). Setting an empty value follows the chat model.

## work_engine.args.action
`get` or `set`.

## work_engine.args.model
Model to set (`claude-...` or `agy:<id>`). A Claude model can end with an effort (`claude-opus-5-5-high`); without one the saved effort stays.

## work_handoff
Hands an in-progress or stopped Run/chat to another engine: cut safely → turn the chat·tool progress into a carry-over record → switch the model and continue in a new engine session.

## work_handoff.args.target
Run id or chat session id.

## work_handoff.args.model
Model to hand off to (usually `agy:<id>`).

## work_run_control
Run control: `list` · `of_task` · `start` · `reply` · `stop` · `restart` · `restart_session` · `approve` · `accept` · `discard` · `delete` (stops and deletes the Run; the task and other Runs stay) · `undelete`.

## work_run_control.args.action
Action to perform.

## work_run_control.args.run
Target Run id (reply·stop·restart·restart_session·approve·accept·discard·delete·undelete).

## work_run_control.args.task
Task reference (`of_task` · `start`).

## work_run_control.args.text
Message to send (`reply`).

## work_run_control.args.note
Full work spec (`start`).

## work_run_control.args.role
Role (`start`): `developer` · `designer` · `planner` · `manager` · `ai` · `marketing` · `sales` · `hr` · `learning` · `legal` · `life`, or a role the user made in Settings → Skills. A role that is turned off is refused, and the error lists the ones you can choose.

## work_run_control.args.model
Model (`start`). A Claude model can end with an effort (`claude-opus-5-5-high`).

## work_run_control.args.state
State filter (`list`).

## work_run_control.args.request_id
Approval request id (`approve`).

## work_run_control.args.allow
Whether to allow (`approve`, default true).

## work_run_control.args.limit
Maximum count (`list`).

## work_chat_control
Chat control: `rooms` · `processes` · `create` · `room_of_task` · `send` · `stop` · `approve` · `set_model` · `set_done` · `delete`. `approve` and `delete` show a user approval card.

## work_chat_control.args.action
Action to perform.

## work_chat_control.args.session
Target chat session id.

## work_chat_control.args.task
Task reference (`create` · `room_of_task`).

## work_chat_control.args.text
Message to send (`send`).

## work_chat_control.args.model
Model (`create` · `set_model`). A Claude model can end with an effort (`claude-opus-5-5-high`). A room whose chat has started can only switch to a model of the same engine.

## work_chat_control.args.title
Room title (`create`).

## work_chat_control.args.request_id
Approval request id (`approve`).

## work_chat_control.args.allow
Whether to allow (`approve`).

## work_chat_control.args.done
Whether to move it to the Done group (`set_done`).

## work_chat_control.args.limit
Maximum count (`rooms`).

## work_task_board
The whole Tasks board (per column: backlog · todo · in_progress · in_review).

## work_call
Escape hatch: calls one app server RPC (e.g. `app.item`, `knowledge.search`). Use it only when no other tool does the job. Anything but reading shows a user approval card.

## work_call.args.method
RPC name (`group.method`).

## work_call.args.args
RPC arguments (snake_case JSON).
