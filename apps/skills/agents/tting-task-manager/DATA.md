# tting-task-manager data folder (format version 2)

This folder holds data that tting-task-manager exported, or data that is waiting to be imported into tting-task-manager. The same layout goes both ways: a folder that tting-task-manager exported can be imported into another tting-task-manager as it is, and a folder you write by these rules can be imported too.

## Layout

```
<folder>/
├── README.md        this guide
├── schema.json      JSON Schema of every record kind
├── manifest.json    what this folder is
├── records/
│   ├── 2026-12-17/
│   │   ├── task.jsonl
│   │   └── chat.jsonl
│   ├── 2026-12-18/
│   │   └── memory_activity.jsonl
│   └── undated/
│       └── memory_link.jsonl
└── files/           attachment and picture contents, referred to by `path`
```

- Each `.jsonl` file has one JSON object per line, and each object has a `record` field naming its kind (`task`, `chat`, …). Name the file after the kind it holds.
- Records are split by day: `records/<YYYY-MM-DD>/` holds the records made on that day. Kinds that have no time of making (`memory_link`, `graph_node`, `graph_edge`) go in `records/undated/`.
- Days are counted in the time zone in `manifest.json` (`timezone`, `Asia/Seoul`). A record made at `2026-12-17T16:30:00Z` is made on 2026-12-18 in Seoul and goes in `records/2026-12-18/`.
- Lines can be in any order, and files can be split further (`task-1.jsonl`, `task-2.jsonl`). tting-task-manager reads every `.jsonl` file under `records/`.

## manifest.json

```json
{
  "format": "tting-task-manager-data",
  "version": 2,
  "timezone": "Asia/Seoul",
  "exported_at": "2026-12-18T03:15:00Z",
  "made_by": "convert.py from Jira",
  "app": {"name": "tting-task-manager", "version": "0.1.49"},
  "range": {"from": "2026-12-01", "until": "2026-12-18"},
  "counts": {"task": 12, "chat": 3},
  "days": {"2026-12-17": 9, "2026-12-18": 6}
}
```

`format` and `version` are required. tting-task-manager writes the rest when it exports: `exported_at` is when the folder was made (UTC), `range` is the days that were asked for (empty means everything), `counts` and `days` are the number of records per kind and per day. A folder you make for importing needs only `format`, `version`, `timezone` and, if you like, `made_by`.

## Which day a record goes in

The day the record was made: the first field below that has a time.

| record | day from | section |
|---|---|---|
| `task` | `created_at`, else `updated_at` | tasks |
| `chat` | the first message's `at`, else `started_at` | chats |
| `run` | `started_at`, else `updated_at` | runs |
| `folder` | `created_at` | tasks |
| `preview_comment` | `created_at` | tasks |
| `file` | `created_at` | files |
| `memory` | `created_at`, else `updated_at` | memory |
| `memory_activity` | `occurred_at` | memory |
| `memory_link` | — (`undated/`) | memory |
| `vault_doc` | `created_at` | vault |
| `graph_node`, `graph_edge` | — (`undated/`) | graph |
| `knowledge` | `created_at` | knowledge |
| `knowledge_judgment` | `at` | knowledge |
| `knowledge_conflict` | `created_at` | knowledge |
| `note` | `created`, else `updated` | notes |

A record without any of these times goes in `undated/`. A chat that went on for several days is several `chat` records with the same `id`, one per day, each holding that day's messages.

A record in the wrong day folder is still imported, with a warning that names the right folder.

## Records

`schema.json` has every kind with its fields, the required ones and an example. The most used:

- `task`: `id`, `title` required. Also `kind` (`task`, `note`, `comment`), `body` (Markdown), `status`, `due` (`YYYY-MM-DD`), `tags`, `assignee`, `source` + `source_id` (where it came from), `url`, `parent` (the task a comment belongs to), `created_at`, `updated_at`, `done_at`.
- `chat`: `id` required. `title`, `task`, `topic` (the name of the topic that groups it with other chats; made when it is not there), `parent` (the `id` of the chat that delegated this one; put the parent first), `role` (what a delegated chat is for), `messages` (`seq`, `role` `user` or `assistant`, `text`, `at`), `started_at`, `last_at`.
- `folder`: a folder of tasks: `id`, `name` required. `parent` (the folder it is in), `kind` (`folder`, `epic`, `story`, `sprint`, `milestone`, `project` or a name of your own), `tasks` (ids of the tasks in it), `workspace`, `project`.
- `preview_comment`: a comment on a document a Run or chat made for a task: `id`, `task`, `body` required. `file` (its path), `quote`, `answer_state`, `answer`.
- `memory`: a message, mail, document or person collected from a service: `kind`, `source`, `source_id` required.
- `vault_doc`: a Markdown file of a vault, front matter included: `vault`, `path`, `text` required.
- `note`: a Note page: `path`, `title` required.

Rules for every kind:

- **ids.** Give every record a stable `id` that starts with the name of the system it came from (`jira:OPS-12`, `slack:C01/1712.33`). Use the same id every time the same thing is converted, so importing again changes it instead of making a copy. Records point at each other by these ids (`task`, `parent`, `chat`).
- **times.** RFC 3339 with an offset or `Z`: `2026-12-18T09:30:00+09:00`. Days alone are `YYYY-MM-DD`.
- **files.** A `file` record points at its content with `path` (`files/<id>/<name>`, inside this folder) or carries it in `base64`.
- **unknown fields** are skipped. `null` is the same as leaving the field out.
- **secrets.** Never put sign-ins, tokens, passwords or API keys in records. tting-task-manager masks secrets it finds in texts on export and on import.

## Importing

In tting-task-manager: Settings → Import & export → Import, pick this folder. tting-task-manager first shows what would happen per kind (new, changed, unchanged, different, failed) and changes nothing until you press Import.

Through MCP (`tting-task-manager-connect`): `import_data` with `path` set to this folder, `dry_run: true` first.

When a record is already in tting-task-manager:

| `mode` | missing | already there but different |
|---|---|---|
| `merge` (default) | added | changed when the imported one is newer (`updated_at`); a vault document that differs is kept and reported |
| `add_only` | added | left as it is |
| `overwrite` | added | replaced; the old data is kept under `~/.tting/data/backup/before-import-<time>/` |

Importing never deletes anything, never starts a Run and never calls a model. A record that is wrong fails alone; the rest go in. The result lists the first 50 problems and warnings with their file and line.

## Converting data from another system (for AI agents)

Use this when the user asks you to bring data from another tool (Jira, Linear, Notion, Trello, Slack, ChatGPT, a spreadsheet, …) into tting-task-manager.

1. **Make the folder.** Call `prepare_data_folder` with an absolute folder path the user agrees on. It writes this guide, `schema.json`, `manifest.json` and an empty `records/`. Without the MCP tools, the user can make the same folder in Settings → Import & export → "Make a folder for AI".
2. **Look at the source data** the user points you to (an export file, an API the user can reach, a folder). Read `schema.json` for the kinds you will write. Map each source item to a record kind; put what does not fit into `body` or `meta`.
3. **Write the conversion script in that folder**, for example `scripts/convert.py` or `scripts/convert.mjs`. Use a language that is installed on this computer (check `python3 --version` or `node --version` first) and only its standard library unless the user agrees to install more. The script:
   - reads the source data and never changes it,
   - writes one record per line into `records/<day>/<record>.jsonl`, choosing the day by the table above,
   - gives every record a stable id from the source's own id,
   - rewrites `records/` from scratch each run, so running it again gives the same files,
   - prints how many records it wrote per kind.
4. **Run it**, then check the folder without changing anything: `import_data` with `path` and `dry_run: true`. Fix the script for every problem and warning and run both again until there are none.
5. **Show the user** the counts per kind and a few sample records, and let the user import: either you call `import_data` without `dry_run` after the user says so, or the user picks the folder in Settings → Import & export.

Keep the script and the folder: the user can run the script again later to bring in what changed.

A small script that turns a CSV of tickets into tasks:

```python
import csv, json, pathlib, shutil
from datetime import datetime
from zoneinfo import ZoneInfo

ROOT = pathlib.Path(__file__).resolve().parent.parent
SEOUL = ZoneInfo("Asia/Seoul")
records = ROOT / "records"
shutil.rmtree(records, ignore_errors=True)

count = 0
with open("/path/to/tickets.csv", newline="") as f:
    for row in csv.DictReader(f):
        made = datetime.fromisoformat(row["created"]).astimezone(SEOUL)
        task = {
            "record": "task",
            "id": f"tracker:{row['key']}",
            "title": row["summary"],
            "body": row["description"],
            "status": "done" if row["status"] == "Closed" else "todo",
            "source": "tracker",
            "source_id": row["key"],
            "created_at": made.isoformat(),
        }
        day = records / made.date().isoformat()
        day.mkdir(parents=True, exist_ok=True)
        with open(day / "task.jsonl", "a") as out:
            out.write(json.dumps(task, ensure_ascii=False) + "\n")
        count += 1
print(f"task: {count}")
```

## Exporting

Settings → Import & export → Export, or `export_data` through MCP. Pick the sections and, if you like, a range of days (`from`, `until`, both included); records are picked by the day they were made, and `undated/` records come only with a full export. tting-task-manager makes a new folder `tting-task-manager-<YYYYMMDD-HHMMSS>` (local time) with this guide, `schema.json`, `manifest.json` (`exported_at`), `records/` and `files/`.

Not in exports: sign-ins, tokens and passwords, settings, plugins and their data, automations, the send queue, notifications, search history, and what only means something on this computer (session ids, working folders, icon positions, indexes and caches).
