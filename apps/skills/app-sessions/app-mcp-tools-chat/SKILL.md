---
name: app-mcp-tools-chat
description: Chat engine tool descriptions for the app MCP — authorize.
---
# Chat engine tools

## authorize
Call only when a source (Slack · GitHub · Linear · Notion · Calendar · Mail) permission has expired and a tool returns an authentication error. Re-authorizes, and when this turn ends, relaunches the chat process with the new permissions and continues. If the response is `pending`, show `url` to the user as is, ask them to open it, then end the turn.

## authorize.args.source
Source to re-authorize: `slack` · `github` · `linear` · `notion` · `calendar` · `mail`.

## authorize.args.account
Account name from settings (e.g. `work_linear`). Empty means the first account of that source.
