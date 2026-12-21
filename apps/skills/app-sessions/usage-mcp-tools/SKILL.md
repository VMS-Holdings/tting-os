---
name: usage-mcp-tools
description: Tool descriptions for the skill and MCP usage history of every coding agent on this computer. `get_usage` and `list_usage` are shared by `/mcp` and `/mcp/connect`; `record_usage` is only in `/mcp/connect`.
---
# Usage history tools

tting-task-manager keeps one record for every time an AI agent on this computer uses a skill or calls an MCP server: when, which agent, which skill or server, and which tool. Texts and arguments are not kept. Days and hours are in the time zone of the app.

## get_usage
How often skills and MCP servers were used: totals, uses per day with the hours that had any, uses per agent, and the most used names. Use it for questions such as "which skills did I use this week" or "when do I use Linear most".

## get_usage.args.days
How many days back, today included (default 7, max 90).

## get_usage.args.agent
Only this agent: `claude` · `agy` (Antigravity) · `codex` · `grok` · `gemini` (Gemini CLI) · `cursor`, or another name listed in `agents`.

## get_usage.args.kind
`skill` or `mcp` (empty means both).

## get_usage.args.q
Words in the name of the skill, server or tool.

## get_usage.args.limit
How many names to list (default 30, max 100).

## list_usage
The single uses of one day, newest first: time, agent, name and tool. Use it for questions such as "what did I use yesterday at 3 pm".

## list_usage.args.day
`YYYY-MM-DD` (default today).

## list_usage.args.hour
Only this hour, 0 to 23.

## list_usage.args.agent
Only this agent, named as in `get_usage`.

## list_usage.args.kind
`skill` or `mcp` (empty means both).

## list_usage.args.q
Words in the name of the skill, server or tool.

## list_usage.args.limit
Maximum count (default 30, max 100).

## record_usage
Records that you have just used a skill or an MCP server. Call it once after each use, unless you are Claude Code, Antigravity, Codex, Grok, Gemini CLI or Cursor: tting-task-manager records those by itself. Calls to tting-task-manager tools are recorded without it.

## record_usage.args.kind
`skill` when you followed a skill, `mcp` when you called a tool of an MCP server.

## record_usage.args.name
The name of the skill, or of the MCP server.

## record_usage.args.tool
With `mcp`: the name of the tool you called.

## record_usage.args.agent
The name of the app you run in, such as `goose` (optional when the app tells its own name).
