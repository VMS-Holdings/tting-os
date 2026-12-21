---
name: app-mcp-tools-outputs
description: External output tool descriptions for the app MCP (queue_output · list_outputs · draft_mail · edit_output). This is the only gate for external writes.
---
# External output tools

The only path for writing externally (Linear · Slack) is the outputs queue. Allowed: creating Linear issues · comments · review/done state, and Slack DMs to myself only. Channel writes · DMs to others · Notion writes · GitHub comments are rejected. Mail is never sent by a tool: `draft_mail` saves a draft and a person sends it on the Mail screen. KakaoTalk and Microsoft Teams are the same: `send_messenger_message` prepares a message and a person sends it on Today.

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

## draft_mail
Writes an email draft in the app. It does not send: a person reviews the recipients, subject, body and sending connection on the Mail screen and presses Send. Say so when you report back. The connection must have "Send mail" turned on in Settings → Connections (`list_accounts` shows `mail_send`).

## draft_mail.args.body
Plain text body. Do not use Markdown.

## draft_mail.args.to
Recipients: `kim@example.com` or `Kim <kim@example.com>`. For a reply, leave empty to answer the sender.

## draft_mail.args.subject
Subject. For a reply, leave empty to use `Re: <original subject>`.

## draft_mail.args.account
Connection name to send from (see `list_accounts`). Leave empty when only one connection can send. A reply always goes out from the connection that received the mail.

## draft_mail.args.cc
Cc recipients.

## draft_mail.args.bcc
Bcc recipients.

## draft_mail.args.reply_to
Memory item ID of the mail to reply to (an item with `kind: mail` from the memory tools).

## draft_mail.args.attachments
Absolute paths of files to attach, up to 20 files and 20 MB in total. Hidden files and the app's own data are refused.

## draft_mail.args.task
Related task reference (`#<id>`). The sent mail is recorded in that task's activity.

## edit_output
Changes something that has not gone out yet. `update_mail`: changes a mail draft; only what you pass changes. `attach`: adds the file at `path` to a draft. `detach`: takes the attachment `file` off a draft. `cancel`: discards a mail draft, or takes a held, queued or failed output off the send queue. Nothing here sends anything.

## edit_output.args.action
`update_mail` · `attach` · `detach` · `cancel`.

## edit_output.args.id
Id from `draft_mail`, `list_mail(box=written)` or `list_outputs`.

## edit_output.args.to
Full list of recipients (replaces all).

## edit_output.args.cc
Full list of Cc recipients (replaces all).

## edit_output.args.bcc
Full list of Bcc recipients (replaces all).

## edit_output.args.subject
New subject.

## edit_output.args.body
New plain text body (replaces the whole body).

## edit_output.args.account
Connection to send from (see `list_accounts`).

## edit_output.args.path
`attach`: absolute path of the file. Hidden files and the app's own data are refused.

## edit_output.args.file
`detach`: `id` of the attachment.

## list_outputs
Shows the external output queue, most recent first. Can filter by state.

## list_outputs.args.state
State filter: `held` · `queued` · `sending` · `sent` · `failed` · `canceled`.

## list_outputs.args.limit
Maximum count (default 30, max 100).
