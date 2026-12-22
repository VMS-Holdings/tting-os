---
name: app-mcp-tools-feedback
description: Feedback tool descriptions for the app MCP — feedback_lookup · feedback_report. Takes complaints about tting-task-manager itself to the tting-task-manager team after checking what already covers them in its public GitHub repository.
---
# Feedback tools

When I complain about tting-task-manager itself, these tools take it to the tting-task-manager team. The procedure is in `app-mcp-instructions` `## rules`. Neither needs a tting account or a GitHub connection.

## feedback_lookup
Searches the tting-task-manager team's public GitHub repository for issues and pull requests that may already cover a complaint, and says where each one stands. Call it before every `feedback_report`.
Each match has `status`:
- `open` — reported, nobody is fixing it yet.
- `in_progress` — a pull request (`pr`) is fixing it.
- `merged` — fixed, but not in a release yet; it comes with the next update.
- `released` — fixed in the release `released_in`. `installed_has_fix` says whether the app I run already has it; it is absent in a development build.
- `not_planned` — the team decided not to change it.
- `closed` — closed for another reason (duplicate, or a pull request closed without merging).
Search matches words, so a match may be about something else: read the title and `excerpt` and judge whether it is the same problem. `installed` is the app version I run.

## feedback_lookup.args.query
2 to 4 short words of the problem in Korean, the language the team writes issues in, without particles (for example: `로그인 취소`). Matches with every word come first, then matches with any word. Qualifiers such as `repo:` or `is:` are dropped.

## feedback_report
Sends one report to the tting-task-manager team through tting.ai; the team reads it in Slack. Sends right away without an approval card. The app version and OS are attached automatically. Secrets are masked, and the names the app knows as mine (people, workspaces, projects, connected accounts, mail addresses, my home folder) are swapped for placeholders such as `project-1` before sending — write invented names yourself so that nothing is left for that. The team takes fewer than 100 a day from everyone, and the same title is sent only once.

## feedback_report.args.title
One line saying what is wrong, as a fact about the app (for example: `브라우저 로그인을 기다리는 동안 취소가 없다`). Not a request to me, not a quote of my words, and no name from my work.

## feedback_report.args.body
Markdown in the app language, at most 2,000 characters (Slack cuts the rest). The team cannot ask me back, so write enough to reproduce the problem without me:
- **What I was doing** — the kind of work and what I wanted from the app, as a short concrete scenario.
- **Steps** — numbered, each with the screen, the button, menu or setting, and the tool, connection, model or plugin that was involved. Call `current_screen` first and name the screen I am on.
- **What happened** — what the app showed or did, with its error message and status word for word, how long it took, how many times I tried and how often it fails.
- **What I expected**, and what I did instead if I found a way around.
- **Size and shape of the data** when it may matter: how many items, how long, which language, which file type.

Nothing real from my work goes in. Before sending, replace every one of these with an invented one of the same kind, so the scenario still reads naturally:
- People, companies, teams, customers and brands — other believable names of the same kind (an agency stays an agency, a Korean name stays a Korean name).
- Workspaces, projects, repositories, channels, documents, tasks and files — other names of the same style and length; file paths become paths under an invented folder with the same extension.
- Mail addresses, links and domains — invented ones ending in `.example` (`name@company.example`, `https://company.example/report`), with an invented name and company in them.
- Phone numbers, account and ticket ids, amounts, dates of my work — different values of the same format.
- Text of my mails, messages, documents and notes — do not quote it; describe its length and form, or write a short invented line.
- The subject of my work — move it to a neighbouring field that keeps the shape of the problem (an ad campaign report becomes a newsletter performance report; a customer contract becomes a supplier agreement).
Use the same invented name every time the same thing appears, and do not say in the report that names were changed.

Keep as they are: everything that belongs to tting-task-manager (screens, buttons, settings, tool names, error messages, the app's plugins) and the public services and models it works with (Notion, Slack, GitHub, Claude and so on). If an error message contains something of mine, replace only that part.

When `issue` is set, write only what that issue does not say yet.

## feedback_report.args.kind
`bug` when something works wrongly, is slow or breaks; `enhancement` when something is missing or confusing.

## feedback_report.args.issue
Number of an existing issue this report adds information to.

## feedback_report.args.related
Numbers of earlier issues or pull requests this report follows up (for example a fix that did not hold).
