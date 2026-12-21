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
Sends one report to the tting-task-manager team through tting.ai; the team reads it in Slack. Sends right away without an approval card. The app version and OS are attached automatically, and secrets are masked. This computer sends at most 5 a day, the team takes fewer than 100 a day from everyone, and the same title is sent only once.

## feedback_report.args.title
One line saying what is wrong, as a fact about the app (for example: `브라우저 로그인을 기다리는 동안 취소가 없다`). Not a request to me, not a quote of my words.

## feedback_report.args.body
Markdown in the app language with these parts: what I tried, what happened, what I expected, and the screen (`current_screen`). Add steps to reproduce if you know them. When `issue` is set, write only what that issue does not say yet.

## feedback_report.args.kind
`bug` when something works wrongly, is slow or breaks; `enhancement` when something is missing or confusing.

## feedback_report.args.issue
Number of an existing issue this report adds information to.

## feedback_report.args.related
Numbers of earlier issues or pull requests this report follows up (for example a fix that did not hold).
