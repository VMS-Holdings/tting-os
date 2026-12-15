---
name: app-mcp-tools-chat
description: Chat engine tool descriptions for the app MCP — authorize.
---
# Chat engine tools

## authorize
Call only when a source (Slack · GitHub · Linear · Notion · Calendar · Mail) permission has expired and a tool returns an authentication error. Re-authorizes, and when this turn ends, relaunches the chat process with the new permissions and continues. If the response is `pending`, show `url` to the user as is, ask them to open it, then end the turn.

## authorize.args.source
Source to re-authorize: `slack` · `github` · `linear` · `notion` · `jira` · `gcal` (Google Calendar) · `gmail` · `outlook_calendar` · `outlook` (Outlook mail).

## authorize.args.account
Connection name from `list_accounts`. Empty means the first connection of that source. A connection made with a password or key cannot be re-authorized here; ask the user to enter a new one in Settings → Connections.
