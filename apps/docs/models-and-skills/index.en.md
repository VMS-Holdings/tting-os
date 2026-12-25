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

Settings → **Skills** shows roles and skills in four layers.

- **Roles** are what you pick when you delegate a Run: Developer, Designer, Planner, Manager, AI work, Marketing, Sales, HR, Learning, Legal and Personal life. Each role holds skills, and a Run opens only the ones that fit its task, from those you turned on.
- **App instructions** are the instructions tting-task-manager uses in chats, Runs and automations. They are folded at first. Click one to edit it in place or to go back to the original.
- **My directories** holds your library and the directories you added with **Add directory**. Turn a switch on to add a skill to that CLI and off to take it out. A folder that is taken out is not deleted: it is moved to `~/.tting/skill-library/.removed`.
- **From your CLIs** lists the skills and MCP servers of Claude, Antigravity, Codex, Grok, Gemini CLI and Cursor. It is folded at first; opened, it shows the least used first. Open a skill to see its use by day, its tokens, a quality check and, when you press **Review**, a model's review. **Save to library** keeps it in your library.
- **Usage records** gains one line every time a skill or an MCP server is used, in any CLI. There is nothing to turn on, and uses from before you installed the app are filled in where the agent still has them. In the table of days and hours, press a cell to see what was used in that hour, or a date to see the whole day. Only names and times are kept, never the conversation.
- **Install in CLIs** turns the tting-task-manager MCP and skill on or off for each agent. With them on, you can ask that CLI "which skills did I use yesterday?" or work with your tting-task-manager tasks. An AI that is not in the list records its own usage once you add the address in this window as an MCP server.

### Change roles and skills

1. On the right of a role, choose the model and effort its Runs use, and turn the role on or off. A role that is off is not offered when you delegate a Run.
2. Unfold a role to see its skills. Turn each one on or off, or press **Add skill** to bring one from another role or from your own skills, or to write a new one.
3. Press **Edit** on a skill to edit, add and delete the files in its folder right there. Your edits are kept in `~/.tting/skills/role-skills`, and **Restore** brings back the skill that came with the app.
4. **Edit instructions** changes what the role is told. **Restore** on a role brings back its instructions, model and skill switches. Press **Add role** to make your own.
