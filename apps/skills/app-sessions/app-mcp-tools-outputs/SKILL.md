---
name: app-mcp-tools-outputs
description: External output tool descriptions for the app MCP (queue_output · list_outputs). This is the only gate for external writes.
---
# External output tools

The only path for writing externally (Linear · Slack) is the outputs queue. Allowed: creating Linear issues · comments · review/done state, and Slack DMs to myself only. Channel writes · DMs to others · Notion writes · GitHub comments are rejected.

## queue_output
Puts one external output into the send queue (a user approval card appears first). A 5-second loop sends it after checking the allowlist · rate limits (20 per minute, 5 per issue) · rechecking the target issue's state. If the target issue is already closed, it does not send, cancels, and notifies me by DM. If config `outputs.enabled` is false, it only queues.

## queue_output.args.kind
Output kind. `linear_create` (create issue) · `linear_comment` (issue comment) · `linear_state` (move issue to review or done) · `slack_dm` (DM to myself).

## queue_output.args.payload
Content per kind. linear_create: `{title, description?, team?}` · linear_comment: `{issue_id, body}` · linear_state: `{issue_id, state: "review"|"done"}` · slack_dm: `{text}`. issue_id is an identifier such as `AD-123`.

## queue_output.args.task
Related task reference (`#<id>`). Leave empty if none.

## queue_output.args.hold
If true, do not send; keep it on hold (held). It goes out only when the user releases it on screen.

## list_outputs
Shows the external output queue, most recent first. Can filter by state.

## list_outputs.args.state
State filter: `held` · `queued` · `sending` · `sent` · `failed` · `canceled`.

## list_outputs.args.limit
Maximum count (default 30, max 100).
