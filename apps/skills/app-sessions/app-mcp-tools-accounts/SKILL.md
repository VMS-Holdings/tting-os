---
name: app-mcp-tools-accounts
description: Connection tool descriptions for the app MCP (list_accounts). Every tool that takes `account` expects a connection name from here.
---
# Connection tools

The user connects services in Settings → Connections and gives each connection a name ("Work", "Personal"). Tools take that name in `account`, and tool results show it in `account`. The user can rename a connection at any time, so read the names from here instead of remembering them.

## list_accounts
Lists connected services: `name` (pass this as `account`), `note` (when the user wants this connection used), `provider`, `identity`, `status` (`connected` · `needs_reauth` · `expired` · `missing`) and `caps`, what it can do now: `read` · `write` · `mail_read` · `cal_read` · `cal_write`. A write capability appears only when the user turned it on in Settings → Connections. When more than one connection fits, use the notes to choose, and ask the user if it is still unclear.
