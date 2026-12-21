---
name: app-mcp-tools-chat
description: Chat engine tool descriptions for the app MCP — authorize, delegate.
---
# Chat engine tools

## authorize
Call only when a source (Slack · GitHub · Linear · Notion · Calendar · Mail) permission has expired and a tool returns an authentication error. Re-authorizes, and when this turn ends, relaunches the chat process with the new permissions and continues. If the response is `pending`, show `url` to the user as is, ask them to open it, then end the turn.

## authorize.args.source
Source to re-authorize: `slack` · `github` · `linear` · `notion` · `jira` · `gcal` (Google Calendar) · `gmail` · `outlook_calendar` · `outlook` (Outlook mail).

## authorize.args.account
Connection name from `list_accounts`. Empty means the first connection of that source. A connection made with a password or key cannot be re-authorized here; ask the user to enter a new one in Settings → Connections.

## delegate
Hand a separate piece of work to a new conversation that runs beside this one. Use it in a general chat when parts of a request can be done independently (looking into two options, measuring something while you write). There is no limit on how many run at once, but each is a separate AI process, so split only where the parts are really independent. A delegated conversation can delegate again. Their answers come back here together when all have finished, so end your turn after delegating. In a task conversation use `run_request` instead.

## delegate.args.title
Short name of the job, shown in the conversation list (under 60 characters, in the app language).

## delegate.args.message
The whole job, self-contained: goal, scope, what the answer must contain, and any paths or facts it needs, in the app language. The new conversation does not see this one.

## delegate.args.role
Role shown next to the job, such as "research" or "analysis", in the app language.

## delegate.args.model
Model to run it with. Leave empty to use the model of this conversation.
