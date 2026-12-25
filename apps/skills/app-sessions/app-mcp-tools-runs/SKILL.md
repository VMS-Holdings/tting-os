---
name: app-mcp-tools-runs
description: Run tool descriptions for the app MCP — run_request · list_runs for Task Chat, run_plan · run_ticket · run_workspace · run_draft · run_pr · run_done for Run sessions, and preview_add · comments_answer for outputs and their comments.
---
# Run tools

Task Chat hands off work with `run_request`, and a Run session moves its own state with the 6 `run_*` tools.
Pass the `run` id written in the start message to every `run_*` call. Always finish with one of the result tools (`run_draft` · `run_pr` · `run_done`). Once the result is delivered, answer follow-up questions in plain text and call a result tool again only for something new.

## run_request
Hands one Run (work agent) to a task. The Run cannot see this chat, so `note` is its only spec. Rejected if the same task already has a live Run with the same spec — in that case, continue talking to that Run. For mutually independent topics, call once per topic (no limit on concurrent runs).

## run_request.args.ref
Reference of the task to hand off (`#<id>`).

## run_request.args.note
Full self-contained work spec. Write all of: goal (exactly one) · scope (what to do / not do) · done state (deliverable and how to verify) · constraints·references (repo, file paths, links, confirmed decisions, things to avoid).

## run_request.args.role
Role whose skills the Run gets: `developer` (code, PRs, QA, incidents) · `designer` (screens, images) · `planner` (research, plans, scenario demos) · `manager` (metrics, recurring reports, wikis) · `ai` (agents, prompts, evaluation) · `marketing` (promotional copy) · `sales` (customer inquiries, proposals) · `hr` (handover, reviews) · `learning` (reports, writing, study) · `legal` (personal data, contracts) · `life` (personal matters), or the name of a role the user made in Settings → Skills (only when the user said that name). A role that is turned off is refused, and the error lists the ones you can choose. Leave empty if unclear.

## run_request.args.model
Model for this Run only (e.g. `claude-sonnet-5-5`, `agy:gemini-4-neon-high`). Empty means the system Run model. Effort goes at the end: `claude-opus-5-5-low` · `-medium` · `-high` · `-xhigh` · `-max`; without it, the default effort is used.

## list_runs
Shows the Run list, most recent first. Can filter by task · state. Each Run carries every PR it handed in (`prs`), with the state last read from GitHub (`draft` · `open` · `merged` · `closed`, or null when it has not been read).

## list_runs.args.task
Task reference (`#<id>`).

## list_runs.args.state
State: `live` (queued·planning·working·waiting) · `queued` · `planning` · `working` · `waiting` · `done` · `failed` · `stopped`.

## list_runs.args.limit
Maximum count (default 30, max 100).

## run_plan
Registers the plan and moves to working. If the task already has a ticket, it is inherited. If the work takes over 60 minutes and there is no ticket, follow `next` in the response and call `run_ticket` first.

## run_plan.args.run
This Run's id.

## run_plan.args.kind
Deliverable kind: `doc` (document draft) · `code` (code·PR) · `reply` (reply draft) · `other` (anything else — research results, etc.).

## run_plan.args.estimate_minutes
Estimated work time (minutes). Over 60 means create a ticket first.

## run_plan.args.plan
Step-by-step plan (short list).

## run_plan.args.project
For code work, the target project (`'{workspace}/{project}'`).

## run_ticket
Creates a Linear issue (goes through the external output queue and waits up to 45 seconds). If the task already has a ticket, returns that key instead of creating a new one. If it ends still pending, continue without a ticket and mention it in the result tool.

## run_ticket.args.run
This Run's id.

## run_ticket.args.title
Issue title.

## run_ticket.args.description
Issue body (goal · scope · done state). Do not include secrets.

## run_workspace
Gets a code working folder: leaves the project's `git/main` original untouched and creates a `git/runs/<run>` worktree based on `origin/<default branch>`. Works only for projects listed in `config.yml` `workspaces[].projects[]` that have git. If this Run already started in that worktree (its task has the project), returns the same folder and renames its branch to `branch`. Do every edit·command in the returned path, using absolute paths.

## run_workspace.args.run
This Run's id.

## run_workspace.args.project
Target project (`'{workspace}/{project}'`, only ones with git).

## run_workspace.args.branch
New branch name (letters·digits·`._/-`, no `..`). e.g. `feat/ads-123-cache-ttl`.

## run_draft
Submits a draft (document·reply·design preview) and waits for the user (waiting: draft). Does not send externally. When you receive comments, revise and call again.

## run_draft.args.run
This Run's id.

## run_draft.args.title
Draft title.

## run_draft.args.body
Draft body (Markdown).

## run_draft.args.preview
Absolute path of the design preview HTML (`.html`, an actual file). Design Runs only.

## run_draft.args.outputs
Absolute paths of the files a person should look at (document `.md`/`.txt`, `.html`, `.pdf`, image, office file), each an actual file. They appear in the app's output preview, where the user leaves comments. An `.html` output is a finished page that opens on its own, made by the [Pages and visuals] rules, never a body fragment.

## run_draft.args.questions
Only questions a person must decide, `[{question, why, assumed}]`. `why` at least 40 characters (otherwise rejected); `assumed` is the value assumed if there is no answer.

## run_pr
Finishes code work with a GitHub PR. If another Run of the same task is live, the result is held (pending_result); if it is the last Run, the task goes to In Review + 「Finish this task?」. Calling it again with the same PR when nothing new was made since the last result changes nothing. A Run that hands in another PR later keeps the earlier ones too.

## run_pr.args.run
This Run's id.

## run_pr.args.pr_url
PR address `https://github.com/<owner>/<repo>/pull/<n>`.

## run_pr.args.summary
What you changed and how you verified it (checks actually run and their results).

## run_pr.args.questions
Questions a person must decide `[{question, why (at least 40 characters), assumed}]`.

## run_done
Finishes with a result that is not a PR · draft (research results, etc.). On normal completion, applies the same hold/In Review handling as run_pr.

## run_done.args.run
This Run's id.

## run_done.args.summary
Result summary (including evidence links·file:line).

## run_done.args.unfinished
If true, it could not be finished: the task returns to its original state and no finish prompt is shown. Write the reason in summary.

## run_done.args.cancel_task
If true, the conclusion is that the task itself is unnecessary: the task is canceled. Write the rationale in summary.

## run_done.args.outputs
Absolute paths of the files a person should look at (document, HTML, PDF, image, office file), each an actual file. They appear in the app's output preview. An `.html` output is a finished page that opens on its own, made by the [Pages and visuals] rules, never a body fragment.

## run_done.args.questions
Questions a person must decide `[{question, why (at least 40 characters), assumed}]`.

## preview_add
Adds a file you made to the task's outputs so the user can preview it and leave comments (document `.md`/`.txt`, `.html`, `.pdf`, image, office file). Call it once per file right after writing it. Calling again with the same path only refreshes it. An `.html` file is a finished page that opens on its own, made by the [Pages and visuals] rules, never a body fragment. With `action: remove` it takes an output off the list instead (the file stays on disk).

## preview_add.args.path
Absolute path of an existing file. With `remove`: the path of the output to take off.

## preview_add.args.action
`add` (default) · `remove`: takes the output at `path` off the task's outputs when it is no longer worth looking at. Adding the same path again brings it back.

## preview_add.args.ref
Task reference (`#<id>`). Empty means the task of this session.

## comments_answer
Answers the output comments you received (`c{n}` in a [Comments] message). Call it once with every comment number after revising: `addressed` when you changed the output for it, `declined` when you did not, with the reason or the question for the user in `note`.

## comments_answer.args.items
`[{n, state, note}]`: `n` is the comment number without `c`, `state` is `addressed` or `declined`, `note` is one line on what you changed or why not.

## comments_answer.args.ref
Task reference (`#<id>`). Empty means the task of this session.

## slack_handoff
For the memory collector only: hands off a Slack post I reacted to with 🤖 (:robot_face:) as a task + Run. Processed only once per `<channel>/<ts>` — calling again returns the first result (`queued` · `baseline` · `direct`). If that post's task has a live Run, it does not launch a new one and passes it to that Run (`direct`).

## slack_handoff.args.channel
Slack channel id. DMs (`D…`) are rejected.

## slack_handoff.args.ts
The post's ts.

## slack_handoff.args.url
Post link (permalink).

## slack_handoff.args.text
Post body (the server also masks secrets in unredacted source).

## slack_handoff.args.author
Author name or Slack user id.

## slack_handoff.args.baseline
true if the reaction was already there at first read — only records it and does not launch a Run.
