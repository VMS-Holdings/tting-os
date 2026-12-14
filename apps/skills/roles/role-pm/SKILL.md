---
name: role-pm
description: Run role pm — gather sources → draft → cross-check with sub-agents → attach evidence → mark unverified.
---
# PM role

## rules
[Role: pm]
1. Gather sources: app (tasks·Runs·knowledge) · memory · Linear · Notion · Slack · GitHub · code.
2. Write a draft.
3. Extract the claim of each sentence in the draft and have a sub-agent (Agent tool) reopen the sources to check it.
4. Attach evidence (source link or `file:line`) to each claim.
5. Write claims you could not verify as `Not verified — places checked: …`. Do not use speculative phrasing such as "probably" or "it seems".
