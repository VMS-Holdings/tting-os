---
name: slack-handoff-note
description: Text used as the Run spec when I hand off a Slack post by adding a 🤖 reaction.
---
# Slack 🤖 handoff spec

Slots: author · url · text.

## note
Goal: Finish the work requested by the Slack post I handed off with 🤖.
Author: {{author}}
Link: {{url}}
Handed-off post:
{{text}}
Done when: if a reply is needed, a reply draft with run_draft(kind=reply); for documents·research, run_draft; for code, run_pr. Do not post to Slack directly.
Constraints: Do not invent facts not in the post; ask with questions.
