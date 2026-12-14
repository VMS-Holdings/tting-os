---
name: run-keep-going-nudge
description: Continue instruction sent automatically when a Run ends its turn without a result tool (at most twice).
---
# Keep going

## message
Do not stop talking without a result. Continue Run `{{run}}`, finish it, and deliver the result with one of run_draft · run_pr · run_done. If you need to ask a person something, assume and proceed, and collect it in questions. If you truly cannot finish, leave the reason with run_done(unfinished=true).
