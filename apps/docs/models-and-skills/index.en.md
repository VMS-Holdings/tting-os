---
title: Models and skills
summary: Choose models and accounts for your work, and turn skills on and off.
group: settings
order: 2
---

In Settings → **Models**, choose the model and effort for each kind of work. Chats, runs, task checks and batch jobs can each use a different model.

Press **Add account** to sign in to another Claude Code, Antigravity or Codex account with your browser. **Switch** changes the account that tting-task-manager and your terminal use.

When a new version of the Claude Code, Antigravity, Codex or Grok CLI is out, a notification tells you. Open the notification, or go to **CLI version** in Settings → **Models**, and press **Update**: the app runs the update command that matches how the CLI was installed (official installer, Homebrew, npm and so on). If it needs your administrator password, a terminal opens right there. Chats and runs in progress keep going during the update, and you can carry on with them afterwards.

If the CLI of a chosen model cannot be used, the app works with the other CLI's model instead. It goes back to your choice once that CLI works again. A chat that has already started keeps its model.

## Skills

Settings → **Skills** shows the skills on this computer in three layers.

- **tting-task-manager skills** are the instructions tting-task-manager uses in chats, Runs and automations, grouped by where they are used. Click one to edit it in place or to go back to the original.
- **My directories** holds your library and the directories you added with **Add directory**. Turn a switch on to add a skill to that CLI and off to take it out. A folder that is taken out is not deleted: it is moved to `~/.tting/skill-library/.removed`.
- **From your CLIs** lists the skills and MCP servers of Claude, Antigravity, Codex, Grok, Gemini CLI and Cursor. It is folded at first; opened, it shows the least used first. Open a skill to see its use by day, its tokens, a quality check and, when you press **Review**, a model's review. **Save to library** keeps it in your library.
- **Usage records** gains one line every time a skill or an MCP server is used, in any CLI. There is nothing to turn on, and uses from before you installed the app are filled in where the agent still has them. In the table of days and hours, press a cell to see what was used in that hour, or a date to see the whole day. Only names and times are kept, never the conversation.
- **Install in CLIs** turns the tting-task-manager MCP and skill on or off for each agent. With them on, you can ask that CLI "which skills did I use yesterday?" or work with your tting-task-manager tasks. An AI that is not in the list records its own usage once you add the address in this window as an MCP server.
