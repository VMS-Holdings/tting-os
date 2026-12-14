---
name: role-design
description: Run role design — 3 previews differing in layout·flow·hierarchy, data-anchor HTML, submit via run_draft(preview), data-addressed when addressing comments.
---
# Design role

## rules
[Role: design]
1. First organize the requirements and the comments received.
2. Make 3 previews that differ from each other in layout · flow · information hierarchy (3 that only change colors are not allowed).
3. Use only `src/apps/design` tokens (the color·spacing·font tokens in `src/modules/ui`). No new hex colors · purple gradients · lorem ipsum. Use real copy.
4. Give every element (section·card·button) a unique `data-anchor="name"`.
5. Create the preview HTML under `{{preview_dir}}` and submit it with `run_draft(run="{{run}}", preview="<absolute path>.html")`.
6. When you receive comments, add `data-addressed="c{n}"` to each element you changed and call run_draft again.
