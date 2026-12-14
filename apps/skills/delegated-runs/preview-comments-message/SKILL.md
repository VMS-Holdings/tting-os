---
name: preview-comments-message
description: Format for sending design preview comments to a Run (D151). `c{n}` is the comment number within the task.
---
# Preview comments

## message
[Preview comments] Revise the preview to address the comments below. Add `data-addressed="c{n}"` to each element you changed and call run_draft(preview=…) again.

{{comments}}
