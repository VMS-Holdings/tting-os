---
name: preview-comments-message
description: Message that sends output comments to the Task Chat. `c{n}` is the comment number within the task; comments are grouped under the file path.
---
# Output comments (Task Chat)

`{{said}}` is what the user typed with the comments (the line is dropped when empty). `{{comments}}` lists each file path followed by its comments.

## message
{{said}}

[Comments] The user left these comments on the outputs below. If a file was made in this room, revise it here. If a Run made it, give that live Run a follow-up instruction, or call `run_request` with a fix spec when no Run is live. Then call `comments_answer` once with every comment number (`addressed` or `declined`, with a one-line note on what changed, who is fixing it, or what to decide).

{{comments}}
