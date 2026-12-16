---
name: data-mcp-tools
description: Tool descriptions for moving data in and out of tting-os - tasks · chats · Runs · memory · knowledge · graph · vault · Note. Shared by `/mcp` and `/mcp/connect`.
---
# Data tools

tting-os data moves as records: one JSON object each, whose `record` field names its kind. Records refer to each other by `id`. The same records can be imported again without making copies.

## get_data_schema
Read this before `import_data`. Without arguments: every kind of record with its required fields and an example. With `record`: the full JSON Schema of that kind.

## get_data_schema.args.record
One kind of record (optional).

## export_data
Exports tting-os data. By default it writes one bundle file (`.tar.gz`: `manifest.json`, `records/<record>.jsonl`, `files/`) on this computer and returns its path. With `to: inline` it returns the records themselves, one page at a time. Secrets in texts are masked, and account sign-ins, settings and plugins are never included.

## export_data.args.sections
Only these sections (empty means all): tasks, chats, runs, files (attachments), memory (collected messages, documents and people), knowledge (facts and their review), graph, vault, notes.

## export_data.args.to
`file` (default) or `inline`.

## export_data.args.cursor
With `to: inline`, the `next_cursor` of the page before. Keep `sections` the same.

## import_data
Imports records into tting-os: a bundle made by `export_data`, a `.jsonl` file you wrote, or records given here. To bring data from another system, read `get_data_schema`, turn the data into records and give every record a stable `id` that starts with the name of that system (`jira:OPS-12`). Run it with `dry_run: true` first and show the user the counts. Nothing is deleted, no Run is started and importing calls no model. New records show up in search a few seconds later. Returns the counts per kind of record and the first 50 problems.

## import_data.args.path
Absolute path of a `.tar.gz` bundle, a `.jsonl` file (one record per line, any order) or an unpacked bundle folder on this computer.

## import_data.args.records
Records to import, instead of `path`. Use a file for more than about a hundred.

## import_data.args.sections
Only these sections of the bundle (empty means all).

## import_data.args.mode
What to do with a record that is already here. `merge` (default): the newer one wins; a vault document that differs is kept and reported as a conflict. `add_only`: only add what is missing. `overwrite`: the imported one wins; what it replaces is kept under `data/backup/before-import-<time>/`.

## import_data.args.dry_run
true: count what would happen and change nothing.
