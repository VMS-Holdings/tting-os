---
title: Getting started
summary: How the window is laid out and how to move between screens.
group: start
order: 1
---

## The window

![The window: side navigation, heading and title row](shots/layout.en.png)

- **Side navigation** (left) stays on every screen, Settings included. Explorer lists Task, Note, Mail, People, Automations, Graph and Plugins. Help and Settings are at the bottom.
- **Heading** (top) has back and forward, the four tabs, and what is happening across the app: work in progress, AI usage and notifications.
- **Title row**: the right end of every screen has Search (`⌘K`), Merge tasks and New task (`N`).

## Tabs

Switch tabs with the number keys.

- **Today** (`1`) — my turn, today's tasks, the schedule, what you're waiting on, and the scrum. New task puts the cursor in the composer at the top.
- **Task** (`2`) — every task in the workspace. The same screen opens from Task in the side navigation.
- **Chatting** (`3`) — each task has one Task Chat for planning and any number of Runs that do the work. Free chats are here too.
- **Explorer** (`4`) — projects, folders and tasks as folders and files. The tab stays lit when you open a screen from the side navigation (Note, Mail, People …).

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

- One row has the count, the filters (status, topic, search) and the view switch: Board, List and plugin views.
- Drag a card to change its status. **+ Task** under a column adds one there.
- A card shows when a Run is working, or when it waits for your approval, your answer or your review.
- **Merge tasks** turns on merge mode: pick two or more cards and choose the one to keep.

## Explorer

![Explorer: path · icons or list · new project · project folders · archive](shots/explorer.en.png)

- The top level holds the project folders, the folders you made, Note · Mail · People (they open those screens) and the Archive. Tasks without a project show here too.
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

## Workspace

Tasks, chats, folders and projects belong to a workspace. When there are two or more, pick one at the bottom of the side navigation. Today, Task, Chatting and Explorer follow it.

Make and rename workspaces in Settings → Workspace. Renaming carries everything in it and its folder along. It cannot be renamed while one of its Runs is going, and only an empty workspace can be deleted.

## Shortcuts

`⌘K` search · `N` new task · `⌘,` settings (`Esc` goes back) · `⌘/` help · `⌘[` back · `⌘]` forward · `z` undo the last action. In Explorer: arrow keys · `Enter` · `⌘↑` · `F2` (rename) · `⌘⌫` (archive).
