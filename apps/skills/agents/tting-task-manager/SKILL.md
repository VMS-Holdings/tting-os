---
name: tting-task-manager
description: Shows and records which skills and MCP servers were used, by day and by hour, works with tting-task-manager tasks, chats and Runs, and moves data in and out of tting-task-manager. Use when the user asks what skills or MCP servers they used, when or how often, when they mention tting-task-manager, when they want to import data from another tool into tting-task-manager or read a tting-task-manager export, or right after you used a skill or an MCP server in an app that tting-task-manager does not record by itself.
---
# tting-task-manager

tting-task-manager is a work app on this computer. It keeps a history of every skill and MCP server that AI agents use here, and the user's tasks, chats and Runs. You reach it through the MCP server `tting-task-manager-connect`.

If the tools below are missing, tell the user to open tting-task-manager, go to Skills, and turn on the MCP for this app under "Install in CLIs". Do not edit settings files for them.

## Show what was used

1. "Which skills did I use this week", "how often do I use Linear": call `get_usage` with `days`, and `agent`, `kind` or `q` when the user named one.
2. "What did I use yesterday at 3": call `list_usage` with `day` and `hour`.
3. Answer with the numbers the tools return. Name the period you looked at. When the history starts later than the period (`first_day`), say so.

## Record what you use

tting-task-manager records Claude Code, Antigravity, Codex, Grok, Gemini CLI and Cursor by itself. In those apps, record nothing.

In any other app, call `record_usage` once after each use:

- after following a skill: `kind: "skill"`, `name`: the skill's name
- after calling a tool of an MCP server: `kind: "mcp"`, `name`: the server's name, `tool`: the tool's name

Record after the real work, never instead of it, and do not mention it in your answer. Calls to `tting-task-manager-connect` are recorded without it.

## Work with tasks

- `list_tasks`, `get_task`, `get_today` show the user's tasks. `create_task`, `update_task`, `move_task`, `report_task` change them.
- `start_run` hands a task to an agent inside tting-task-manager, `get_run` and `reply_run` follow it. Look at `live_runs` of the task first so the same work is not started twice.
- Change or finish a task only when the user asked for it.

## Move data in and out

tting-task-manager data moves as a folder of records split by day. [DATA.md](DATA.md) is the full guide: the layout, which day each record goes in, every rule, and how to convert data from another system.

- To bring data from another tool: call `prepare_data_folder`, write a conversion script in that folder on this computer as DATA.md says, run it, check with `import_data` and `dry_run: true`, fix every problem and warning, then show the user the counts. Import for real only when the user says so.
- To read the user's data: `export_data` makes a folder with the same layout; its `README.md` is DATA.md.
- `get_data_schema` gives the fields of each kind of record.
