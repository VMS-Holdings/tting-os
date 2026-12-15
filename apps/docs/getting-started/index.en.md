---
title: Getting started
summary: How the window is laid out and how to move between screens.
group: start
order: 1
---

## The window

![The window: side navigation, heading and title row](shots/layout.en.png)

- **Side navigation** (left) stays on every screen, Settings included. Today is at the top. Explorer lists Task, Chats, Note, Mail, People, Automations and Graph, and Extensions lists Plugins and the menus of the plugins you turned on. Help and Settings are at the bottom.
- **Heading** (top) has back and forward, the three tabs (Task, Chatting, Explorer), and what is happening across the app: work in progress, AI usage and notifications.
- **Title row**: the right end of every screen has Search (`⌘K`), Combine tasks and New task (`N`). They work on the screen you are on.

## Today and the three tabs

The app opens on **Today** (`1`), at the top of the side navigation: my turn, today's tasks, the schedule, what you're waiting on, and the scrum.

The three tabs are three ways to look at your tasks. Switch with the number keys. A tab is picked only while you are on its screen.

- **Task** (`2`) — every task in the workspace. The same screen opens from Task in the side navigation.
- **Chatting** (`3`) — each task has one Task Chat for planning and any number of Runs that do the work. Chats that aren’t tied to a task are under Chats in the side navigation.
- **Explorer** (`4`) — projects, folders and tasks as folders and files.

## Today

![Today: the composer, My turn, today's tasks and the schedule](shots/today.en.png)

- Type a title in the composer at the top and press `Enter` to create a task. `⌘Enter` creates it and opens its room.
- **My turn** holds everything that waits for your answer: approvals, questions, results to check, mail drafts, requests, tasks asking to be finished, and connections that need a new sign-in. Open a row to answer it. Tool approvals are answered in the room.
- **Today's tasks** come in this order: due today or overdue, in progress, then by priority. The full list is in the Task tab.
- **Knowledge to check** shows five at a time; the rest opens with the button below them.
- **Schedule** shows today's events from the calendars you connected. Without a calendar it offers to connect one.
- On a first run you see **Get started** with four steps: connect your tools, check the model, write your first task, pick a work folder. It goes away when all four are done or when you close it.

## Task

![Task: filters, views and the board](shots/tasks.en.png)

- One row has the count, the filters (status, topic, assignee, due date, project, search) and the view switch: Board, List and plugin views. In a narrow window, assignee, due date and project sit behind one **Filter** button.
- Set the assignee, due date and project with the buttons under the new-task field or from a card's `⋯` menu. Type `@name` in the title and, if that person is in People, the app offers them as the assignee.
- Drag a card to change its status. **+ Task** under a column adds one there.
- A card shows when a Run is working, or when it waits for your approval, your answer or your review.
- **Combine tasks** lets you pick two or more cards and choose the one to keep.

## New task and Combine tasks

- **New task** (`N`): on Today and in Explorer the cursor goes to the input on that screen. On any other screen the same input opens in a small window. Press `Enter` and you stay where you were; click the notice to open the task. `⌘Enter` creates it and opens its room.
- **Combine tasks**: on Task and in Explorer you pick on that screen. On any other screen a window opens: find the tasks, pick two or more and choose the one to keep.

## The task room

![The task room: assignee, due date, project and an approval card](shots/room.en.png)

- Click a card to open its room in Chatting. Change the assignee, due date and project right in the head. A task with no assignee is yours.
- A task that came from outside, such as Linear, changes here only. The original stays as it is.
- Before the agent uses a tool it shows an **approval card** that says what it wants to do. **Show the raw request** opens what the tool received.

## From mail and notes to tasks

![Note: Make a task and the tasks made from the page](shots/note.en.png)

- **Mail**: press **Make a task** on a received mail or in the open mail. The title is filled in; press `Enter` to create it. The head of the task room leads back to the mail.
- **Note**: press **Make a task** in the page head. With text selected it uses the selected lines; otherwise it uses the checklist lines not yet checked. With several lines you choose one task per line or one task for all. The tasks you made are listed next to the button.
- **Inbox memo**: press **Make it a task** on the row.

## Explorer

![Explorer: path · icons or list · new project · project folders · archive](shots/explorer.en.png)

- Explorer holds tasks only. The top level has the project folders, the folders you made and the Archive (finished tasks). Tasks without a project show here too.
- **New task** (`N`) opens an input on this screen. Type a title and press `Enter`: the task goes into the folder you are looking at (and its project). **Combine tasks** works here too: pick two or more task files and choose the one to keep.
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

- **Work** lists what is running or waiting for you: Runs, approvals, questions, results to review, collection, scheduled jobs and Marketplace runs. It shows the latest five; open the rest with the button under them. A row opens its room or screen.
- **AI usage** shows one ring per provider. Hover a ring to see each limit, when it resets and what you spent today. A provider with no usage data has no ring.
- **Notifications** (the bell) keeps what used to pass by as a toast. A notice about something you must answer is marked read once you answer it. Choose which kinds notify you in Settings → Notifications.

## Chats and quick chat

- **Chats** sits under Task in the side navigation. It lists chats that aren’t tied to a task and terminal sessions, by day. **New chat** starts one.
- **Quick chat** is a small window you open from any app with `⌥Space`, or with Quick chat in the tray menu. Press it again, `Esc`, or the X at the top right to close it and go back to the app you were in. Those chats stay in Chats, and **Open in app** continues one there.
- Change or turn off the shortcut in Settings → General. On macOS, if another app uses the same shortcut, both open.

## Where the settings are

- **Settings** (`⌘,`) has Account, Appearance, Notifications, General, Workspace, API keys, Models, Roles & areas, Vaults, Connections, Command line, Diagnostics and Advanced. Hover a menu to see what it holds.
- The plugin channel and each plugin's settings are on the **Plugins** screen, under Extensions in the side navigation. **Run in tting** is under **Run settings** on the **Marketplace** screen.
- Scheduled runs, scheduled prompts, starting runs on many tasks and system loops are on the **Automations** screen.

## Workspace

Tasks, chats, folders and projects belong to a workspace. When there are two or more, pick one at the bottom of the side navigation. Today, Task, Chatting and Explorer follow it.

Make and rename workspaces in Settings → Workspace. Renaming carries everything in it and its folder along. It cannot be renamed while one of its Runs is going, and only an empty workspace can be deleted.

## Shortcuts

`⌘K` search · `N` new task · `⌘,` settings (`Esc` goes back) · `⌘/` help · `⌘[` back · `⌘]` forward · `z` undo the last action · `⌥Space` quick chat (from any app). In Explorer: arrow keys · `Enter` · `⌘↑` · `F2` (rename) · `⌘⌫` (archive).
