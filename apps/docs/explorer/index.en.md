---
title: Explorer and projects
summary: Sort tasks into folders and choose the folder where AI works.
group: work
order: 2
---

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

## Workspace

Tasks, chats, folders and projects belong to a workspace. When there are two or more, pick one at the bottom of the side navigation. Today, Task, Chatting and Explorer follow it.

Make and rename workspaces in Settings → Workspace. Renaming carries everything in it and its folder along. It cannot be renamed while one of its Runs is going, and only an empty workspace can be deleted.
