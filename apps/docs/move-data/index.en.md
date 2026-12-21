---
title: Moving your data
summary: Export, import, and bring in data from other tools.
group: settings
order: 3
---

Move tasks, chats, Runs, attachments, memory, knowledge, the graph, vaults and notes in **Settings → Import & export**.

- **Export** makes a new folder `tting-task-manager-<date>-<time>`. Records are split into folders by the day they were made (`records/2026-12-18/task.jsonl`), next to the guide `README.md`, `schema.json` and a `manifest.json` with the time of the export. You can also pick days and export only what was made then.
- **Import** takes a folder that tting-task-manager exported or that follows the same rules. It first shows how many records per kind would be new, changed, unchanged, different or failed, and nothing changes until you press Import. Importing the same folder twice makes no copies, and nothing is deleted.
- **Data from another tool**: make a folder with "Make a folder for the AI" and paste the text shown there into an agent such as Claude Code. The agent reads the guide in the tting-task-manager skill you put into the CLI, writes a script on this computer that converts your data, and fills the folder. Then import that folder.
- Passwords, sign-ins, settings and plugins are never included. On a new computer, connect your services again.

You can also ask in a chat ("export all my data"), and other agents connected in **Settings → Command line** can do the same.
