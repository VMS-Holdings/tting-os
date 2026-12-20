---
name: app-mcp-tools-screen
description: Screen tool descriptions for the app MCP (current_screen · open_screen).
---
# Screen tools

The desktop app shows one screen at a time. These tools tell you which one the user is looking at and let you open another.

## current_screen
Shows the screen the user is looking at right now: `screen` plus, when there is one, the open task (`task`), conversation (`session`) or settings menu (`tab`). Call it when a request refers to "this", "here" or "this screen".

## open_screen
Opens a screen in the desktop app for the user. Use it when the user asks to open, show or go somewhere. It only navigates; it changes no data.

## open_screen.args.screen
`today` · `tasks` (task board) · `rooms` (task chat rooms) · `explorer` (folders) · `chats` (general chats) · `note` · `mail` · `people` · `trigger` (automations) · `graph` · `plugins` · `help` · `settings`.

## open_screen.args.task
Task reference (`#<id>`) to open with `rooms`.

## open_screen.args.session
Conversation id to open with `chats`.

## open_screen.args.tab
Settings menu to open with `settings`: `account` · `appearance` · `notifications` · `assistant` · `general` · `workspace` · `models` · `work` · `skills` · `lab` · `status` · `connections` · `data` · `tools` · `diagnostics` · `advanced`.
