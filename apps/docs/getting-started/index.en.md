---
title: Getting started
summary: How the window is laid out and how to move between screens.
group: start
order: 1
---

## The window

![The window: side navigation, heading, title row and input](shots/layout.en.png)

- **Side navigation** (left) stays on every screen except Settings. Today is at the top. Explorer lists Task, Free chats, Note, Mail, People, Automations and Graph, and Extensions lists Plugins and the menus of the plugins you turned on. Help and Settings are at the bottom. The button at the top shrinks it to icons.
- **Heading** (top) has back and forward, and what is happening across the app: work in progress, AI usage and notifications. When you open Task, its three tabs (Task, Chatting, Explorer) appear here too.
- **Title row**: it holds the buttons of that screen. Today and the three tabs (Task, Chatting, Explorer) also have Search and Combine tasks at the right end. The shortcuts for Search (`⌘K`) and New task (`N`) work on every screen.
- **Task and chat input**: on Today and the three tabs an input floats at the bottom. Write new tasks here, and what you want to say in a room.

## Today and the three tabs

The app opens on **Today** (`1`), at the top of the side navigation: my turn, today's tasks, the schedule, what you're waiting on, and the scrum.

The three tabs are three ways to look at your tasks. They appear in the heading only while Task is open. The number keys take you there from any screen.

- **Task** (`2`) — every task in the workspace. The same screen opens from Task in the side navigation.
- **Chatting** (`3`) — each task has one Task Chat for planning and any number of Runs that do the work. Chats that aren’t tied to a task are under Free chats in the side navigation.
- **Explorer** (`4`) — projects, folders and tasks as folders and files.

## Today

![Today: the task input, My turn, today's tasks and the schedule](shots/today.en.png)

- Write a task in the input at the bottom and press `Enter`: it shows up in Today's tasks.
- **My turn** holds everything that waits for your answer: approvals, questions, results to check, mail drafts, requests, tasks asking to be finished, messages to mark as a task or not, and connections that need a new sign-in. Open a row to answer it. Tool approvals are answered in the room.
- **Today's tasks** come in this order: due today or overdue, in progress, then by priority. The full list is in the Task tab.
- **Knowledge to check** shows five at a time; the rest opens with the button below them.
- **Schedule** shows today's events from the calendars you connected. Without a calendar it offers to connect one.
- On a first run you see **Get started** with four steps: connect your tools, check the model, write your first task, pick a work folder. It goes away when all four are done or when you close it.

## Task

![Task: filters, views and the board](shots/tasks.en.png)

- One row has the count, the filters (status, topic, assignee, due date, project, search) and the view switch: Board, List and plugin views. In a narrow window, assignee, due date and project sit behind one **Filter** button.
- Set the assignee, due date and project with the buttons in the input or from a card's `⋯` menu. Type `@name` in the title and, if that person is in People, the app offers them as the assignee.
- Drag a card to change its status. **+ Task** under a column adds one there.
- A task is marked Working, Needs approval, Question waiting or Review result. The same badge shows on the board and the list, in the room list and the room head of Chatting, on Today, in People, in Explorer and under the running work. When a task's chat has a reply you haven't read, the task is marked New reply until you open its room.
- **Combine tasks** lets you pick two or more cards and choose the one to keep.

## New task

![The new task input: attach, model, effort, assignee, due date and project](shots/input.en.png)

- Write what needs doing, pick a model and how much effort it puts in, and press `Enter`. The first line becomes the title, and the whole text goes to that model as the first message of the task's chat. You stay where you were; click the notice to open the room.
- `⌘Enter` creates the task and opens its room. `⇧Enter` adds a line.
- On other screens, such as Note, Mail or Settings, press `N` and the same input comes up. `Esc` closes it.
- **Attach files**: pick them with the clip button, drop them on the input, or paste a copied image. The AI sees pictures right away; for other files it gets the file location and opens them from there. The app keeps a copy and leaves your file as it is.
- Without a signed-in model, only the task is created.

## Combine tasks

On Task and in Explorer you pick on that screen. On any other screen a window opens: find the tasks, pick two or more and choose the one to keep.

## The task room

![The task room: assignee, due date, project and an approval card](shots/room.en.png)

- Click a card to open its room in Chatting. Change the assignee, due date and project right in the head. A task with no assignee is yours.
- What you write in the input below goes to the AI in this room; with a Run open on the right, it goes to that Run. Click **Send to** in the input to switch to this task's chat, another room or a new task. Files attached to the task are under **Attachments** in the room head.
- A task that came from outside, such as Linear, changes here only. The original stays as it is.
- **Split** opens another Run or an output to the right or below. Up to four fit, and each task remembers its arrangement. **Show only one** keeps just the pane you picked.
- Before the agent uses a tool it shows an **approval card** that says what it wants to do. **Show the raw request** opens what the tool received.

## From mail and notes to tasks

![Note: Make a task and the tasks made from the page](shots/note.en.png)

- **Mail**: press **Make a task** on a received mail or in the open mail. The title is filled in; press `Enter` to create it. The head of the task room leads back to the mail.
- **Note**: press **Make a task** in the page head. With text selected it uses the selected lines; otherwise it uses the checklist lines not yet checked. With several lines you choose one task per line or one task for all. The tasks you made are listed next to the button.
- **Inbox memo**: press **Make it a task** on the row.

## Connections

In **Settings → Connections**, press **Add account** next to a service. Each service takes as many accounts as you need. A new account starts with **Show as tasks** and **Allow writing** checked. Clear a box before you connect if you do not want it.

- **Notion, Linear, Atlassian, Trello**: sign in with your browser. There is nothing to paste.
- **GitHub**: sign in with your browser too. The app shows a code to enter on the GitHub page. This uses GitHub's own tool `gh`; if it is not installed, the window shows where to get it.
- **Email**: each service has its own row, such as Google Gmail, Naver Email and iCloud Mail. If yours is not listed, use **Other email** and enter your address; the servers are filled in for known services. Most of them need an app password; the window shows where to make it. Outlook.com and Microsoft 365 do not accept a password for mail.
- **Calendars**: connect Google Calendar, Outlook or iCloud with the calendar's own address (read only), or any CalDAV server. Naver Calendar is connected separately from Naver Email.
- **KakaoTalk** (Mac): reads and sends with the KakaoTalk app on this computer. Press **Connect** under **Messenger** and turn on tting-task-manager under Accessibility in System Settings. From then on incoming messages are collected, and you can ask AI to find or sum up KakaoTalk chats. A message AI writes goes out only after you check it on Today and press **Send**.
- **Microsoft Teams** (Mac, Windows): reads the recent chats that the Teams app keeps on this computer, without marking them as read. Sign in to the Teams app and press **Connect** under **Messenger**. On a Mac, also turn on tting-task-manager under Full Disk Access in System Settings and reopen the app. Sending works on a Mac and needs Accessibility turned on too. A message AI writes goes out only after you press **Send** on Today, and it cannot be sent to a channel.
- **Slack**: connect through a Slack app you create in your own workspace. Its settings are already filled in. Once connected, AI can search and read Slack and write messages for you. A message goes out only after you press **Send** on Today. For the steps, see [Connect Slack](../slack/index.md).
- **Figma and Microsoft** do not accept a browser sign-in from this app yet.

## From connections to tasks (Task MCP)

In **Settings → Connections → Task MCP**, turn on the accounts to use for tasks, and your work in those accounts comes in as tasks. If you have several accounts for one service, turn each one on separately. It works with Notion, mail, GitHub, Linear, Jira, Trello, Slack, KakaoTalk and Microsoft Teams. If you need another service, use **Open a GitHub issue** on that screen.

- **Work assigned to you** becomes a task at once: issues, cards, review requests and Notion items.
- For **messages and comments that call you, and mail you receive**, AI decides whether each one is a task. When it is unclear, choose **Make it a task** or **Not a task** in My turn on Today.
- **Received** shows why AI decided so, and you can change it. AI follows your choice next time.
- In **Task MCP settings**, write what counts as a task and pick the workspace for the tasks. For Notion, add links to the databases to start reading.
- Mentions, comments and changes in your **Notion inbox** come in by mail. Connect the mail account that gets your Notion notifications, and turn on **Always send email notifications** in Notion's notification settings. A digest of many changes stays in **Received** and does not become a task.
- When the status, title, due date or comments change in the original, the task changes too. Nothing is written to the original.

## Explorer

![Explorer: path · icons or list · new project · project folders · archive](shots/explorer.en.png)

- Explorer holds tasks only. The top level has the project folders, the folders you made and the Archive (finished tasks). Tasks without a project show here too.
- The small path next to the title (`› workspace › folder`) takes you to the folders above.
- A task you write in the input below goes into the folder you are looking at (and its project). **Combine tasks** works here too: pick two or more task files and choose the one to keep.
- Double-click a folder to go in. Tasks in progress or in review gather in the **In progress** group; the other tasks show as files. Double-click a task to open its room in Chatting.
- Drag a task or a folder onto a folder to move it. Dropping a task on the **Archive** finishes it; right-click it in the Archive to restore it.
- Right-click menu: new folder, rename, emoji, kind (epic, user story, sprint, milestone or your own), info, archive.
- Switch between **Icons** and **List**. Arrow keys move, `Enter` opens and `⌘↑` goes up one folder. `z` undoes what you just did.

## Projects and where the work happens

![Works in: the room head and New run](shots/place.en.png)

- Make one with **New project** at the top of Explorer: a git address, a folder on this computer, or an empty project. A folder is copied; your own folder is not changed.
- A project is kept in `~/.tting/workspace/<workspace>/project/<name>/`.
- When a task has a project, its Runs work in that project's working folder. A project with git gives every Run a new branch and folder; one without git works in its `files` folder. A task without a project works in the workspace folder.
- **Works in** is shown in the room head, on the card that starts a Run and on the approval card for a new Run, so you see the folder and the branch before it starts. Click it to open the folder.
- Right-click a project folder to rename or delete it. Deleting keeps its tasks and moves the working folder to the `.trash` folder of the workspace.

## What is happening now

- **Work** lists what is running or waiting for you: Runs, approvals, questions, results to review, collection, scheduled jobs and Marketplace runs. **My turn** counts what needs an answer from you. The five most urgent are listed, and a row opens its room or screen.
- **See details** opens **Work status**, grouped in this order: my turn, cut off or failed, finished but not seen, working. Pick a row and its chat or Run opens on the right, so you can approve and answer without leaving the screen. Finished work moves to Seen when you open the result or click **Mark as seen**.
- If you quit while a chat is still answering, the app asks first. **Keep in tray** closes only the window and the work goes on.
- **AI usage** shows one ring per provider. Hover a ring to see each limit, when it resets and what you spent today. A provider with no usage data has no ring.
- **Notifications** (the bell) keeps what used to pass by as a toast. A notice about something you must answer is marked read once you answer it. Choose which kinds notify you in Settings → Notifications. After you sign in to tting, new tting notifications show here too, and the kinds you turn on go to your tting inbox.

## Free chats and quick chat

- **Free chats** sits under Task in the side navigation. It lists chats that aren’t tied to a task and terminal sessions, by topic, or by day until you make one. **New chat** starts one.
- **Topics**: make one with **New topic** and drag chats onto it. Drop a chat on another chat to group the two in a new topic. Deleting a topic keeps its chats.
- **Split** opens another chat of the same topic, or the files this chat made, beside it or below. Drag a pane by its title row to move it, and drag a border to resize it. Each topic remembers its arrangement. A chat without a topic does not.
- **Files**: documents, code, HTML, PDFs and pictures the chat wrote show as cards under the answer. **Preview** opens one in the next pane.
- **Delegated**: for a big request, the AI may hand parts of it to other chats. They sit under the original chat in the list and are for reading only. Keep talking in the original chat.
- If the app closes in the middle of an answer, the answer continues the next time you open it. If it still can’t finish after a few tries, **Get the answer again** appears under what was written.
- **Quick chat** is a small window you open from any app with `⌥Space`, or with Quick chat in the tray menu. Press it again, `Esc`, or the X at the top right to close it and go back to the app you were in. Those chats stay in Free chats, and **Open in app** continues one there.
- Change or turn off the shortcut in Settings → General. On macOS, if another app uses the same shortcut, both open.

## Skills

Settings → **Skills** shows the skills on this computer in three layers.

- **tting-task-manager skills** are the instructions tting-task-manager uses in chats, Runs and automations, grouped by where they are used. Click one to edit it in place or to go back to the original.
- **My directories** holds your library and the directories you added with **Add directory**. Turn a switch on to add a skill to that CLI and off to take it out. A folder that is taken out is not deleted: it is moved to `~/.tting/skill-library/.removed`.
- **From your CLIs** lists the skills and MCP servers of Claude, Antigravity, Codex, Grok, Gemini CLI and Cursor. It is folded at first; opened, it shows the least used first. Open a skill to see its use by day, its tokens, a quality check and, when you press **Review**, a model's review. **Save to library** keeps it in your library.
- **Usage records** gains one line every time a skill or an MCP server is used, in any CLI. There is nothing to turn on, and uses from before you installed the app are filled in where the agent still has them. In the table of days and hours, press a cell to see what was used in that hour, or a date to see the whole day. Only names and times are kept, never the conversation.
- **Install in CLIs** turns the tting-task-manager MCP and skill on or off for each agent. With them on, you can ask that CLI "which skills did I use yesterday?" or work with your tting-task-manager tasks. An AI that is not in the list records its own usage once you add the address in this window as an MCP server.

## Where the settings are

- **Settings** (`⌘,`) has Account, Remote, Appearance, Notifications, General, Workspace, Models, Roles & areas, Skills, Prompt/Skill test, Service status, Connections, Command line, Diagnostics and Advanced. While it is open, its menu takes the place of the side navigation: **Back to app** at the top, then the settings search and the menus. Back to app or `Esc` returns you to the screen you were on. Hover a menu to see what it holds.
  In Models, **Add account** signs in to another Claude Code, Antigravity or Codex account in your browser, and **Switch** changes the account used by tting-task-manager and your terminal.
- The plugin channel and each plugin's settings are on the **Plugins** screen, under Extensions in the side navigation. **Run in tting** is under **Run settings** on the **Marketplace** screen.
- Scheduled runs, scheduled prompts, starting runs on many tasks and system loops are on the **Automations** screen.

## Moving your data

Move tasks, chats, Runs, attachments, memory, knowledge, the graph, vaults and notes in **Settings → Import & export**.

- **Export** makes a new folder `tting-task-manager-<date>-<time>`. Records are split into folders by the day they were made (`records/2026-12-18/task.jsonl`), next to the guide `README.md`, `schema.json` and a `manifest.json` with the time of the export. You can also pick days and export only what was made then.
- **Import** takes a folder that tting-task-manager exported or that follows the same rules. It first shows how many records per kind would be new, changed, unchanged, different or failed, and nothing changes until you press Import. Importing the same folder twice makes no copies, and nothing is deleted.
- **Data from another tool**: make a folder with "Make a folder for the AI" and paste the text shown there into an agent such as Claude Code. The agent reads the guide in the tting-task-manager skill you put into the CLI, writes a script on this computer that converts your data, and fills the folder. Then import that folder.
- Passwords, sign-ins, settings and plugins are never included. On a new computer, connect your services again.

You can also ask in a chat ("export all my data"), and other agents connected in **Settings → Command line** can do the same.

## Workspace

Tasks, chats, folders and projects belong to a workspace. When there are two or more, pick one at the bottom of the side navigation. Today, Task, Chatting and Explorer follow it.

Make and rename workspaces in Settings → Workspace. Renaming carries everything in it and its folder along. It cannot be renamed while one of its Runs is going, and only an empty workspace can be deleted.

## Shortcuts

`⌘K` search · `N` new task · in the input: `Enter` send · `⌘Enter` create and open the room · `⇧Enter` new line · `⌘,` settings (`Esc` goes back) · `⌘/` help · `⌘[` back · `⌘]` forward · `z` undo the last action · `⌥Space` quick chat (from any app). In Explorer: arrow keys · `Enter` · `⌘↑` · `F2` (rename) · `⌘⌫` (archive).
