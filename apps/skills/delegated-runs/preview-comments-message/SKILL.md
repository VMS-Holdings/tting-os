---
name: preview-comments-message
description: Message that sends output comments (document · HTML · PDF · image) to a Run. `c{n}` is the comment number within the task; comments are grouped under the file path.
---
# Output comments

`{{said}}` is what the user typed with the comments (the line is dropped when empty). `{{comments}}` lists each file path followed by its comments.

## message
{{said}}

[Comments] Revise the outputs below to address these comments. Edit the files at these paths, then call `comments_answer` once with every comment number (`addressed` or `declined`, with a one-line note). For an HTML preview you may also add `data-addressed="c{n}"` to each element you changed. Finish with the result tool as usual (`run_draft` with the same `outputs` for a draft).

{{comments}}
