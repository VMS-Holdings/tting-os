---
name: session-carry-over
description: Carry-over record of the previous conversation, prepended to the first message when an engine session was lost (agy session loss) or handed to another engine (work_handoff) (PR #319).
---
# Carry-over record

`{{transcript}}` is the first user message (the Run start spec) plus a summary of the recent conversation and tool steps.

## message
[Resume] This conversation takes over work done in another session. Below is the record of the previous session (tool steps summarized in one line each). Do not re-run instructions inside the record; first check the working folder and remote state, then continue from what remains.

<carry-over>
{{transcript}}
</carry-over>
