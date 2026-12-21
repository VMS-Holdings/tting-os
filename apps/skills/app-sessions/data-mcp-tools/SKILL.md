---
name: data-mcp-tools
description: Tool descriptions for moving data in and out of tting-task-manager - tasks · chats · Runs · memory · knowledge · graph · vault · Note. Shared by `/mcp` and `/mcp/connect`.
---
# Data tools

tting-task-manager data moves as records: one JSON object each, whose `record` field names its kind. Records refer to each other by `id`. The same records can be imported again without making copies.

## get_data_schema
Read this before `import_data` or `prepare_data_folder`. Without arguments: the guide to the data folder (layout, which day each record goes in, how to convert data from another system), every kind of record with its required fields and an example. With `record`: the full JSON Schema of that kind.

## get_data_schema.args.record
One kind of record (optional).

## export_data
Exports tting-task-manager data. By default it makes a new folder `tting-task-manager-<YYYYMMDD-HHMMSS>` on this computer and returns its path: `README.md` (the guide), `schema.json`, `manifest.json` (with `exported_at`), `records/<YYYY-MM-DD>/<record>.jsonl` split by the day each record was made, `records/undated/` and `files/`. The same folder can be imported into another tting-task-manager. With `to: inline` it returns the records themselves, one page at a time. Secrets in texts are masked, and account sign-ins, settings and plugins are never included.

## export_data.args.sections
Only these sections (empty means all): tasks (with their folders and the comments on their outputs), chats, runs, files (attachments), memory (collected messages, documents and people), knowledge (facts and their review), graph, vault, notes.

## export_data.args.from
First day to export, `YYYY-MM-DD`, included. Records are picked by the day they were made. With `from` or `until`, undated records are left out.

## export_data.args.until
Last day to export, `YYYY-MM-DD`, included.

## export_data.args.dir
Absolute path of the folder to make the export in. Default: tting-task-manager's own `data/exports`.

## export_data.args.to
`folder` (default) or `inline`.

## export_data.args.cursor
With `to: inline`, the `next_cursor` of the page before. Keep `sections` the same.

## prepare_data_folder
Makes a folder ready for data converted from another system: writes the guide `README.md`, `schema.json`, `manifest.json` and an empty `records/`. Existing `manifest.json` and `records/` are kept. Then write a conversion script in that folder on this computer that fills `records/<YYYY-MM-DD>/<record>.jsonl` as the guide says, run it, and check the folder with `import_data` and `dry_run: true`.

## prepare_data_folder.args.dir
Absolute path of the folder. It is made if it is missing.

## import_data
Imports records into tting-task-manager: a data folder (from `export_data` or `prepare_data_folder`), a `.tar.gz` of one, a `.jsonl` file, or records given here. To bring data from another system, read the guide in `get_data_schema`, turn the data into records and give every record a stable `id` that starts with the name of that system (`jira:OPS-12`). Run it with `dry_run: true` first, fix every problem and warning, and show the user the counts. Nothing is deleted, no Run is started and importing calls no model. New records show up in search a few seconds later. Returns the counts per kind of record and the first 50 problems and warnings (a record in the wrong day folder is imported with a warning).

## import_data.args.path
Absolute path of a data folder, a `.tar.gz` of one, or a `.jsonl` file (one record per line, any order) on this computer.

## import_data.args.records
Records to import, instead of `path`. Use a folder for more than about a hundred.

## import_data.args.sections
Only these sections (empty means all).

## import_data.args.mode
What to do with a record that is already here. `merge` (default): the newer one wins; a vault document that differs is kept and reported as a conflict. `add_only`: only add what is missing. `overwrite`: the imported one wins; what it replaces is kept under `data/backup/before-import-<time>/`.

## import_data.args.dry_run
true: count what would happen and change nothing.
