---
title: Before you start
summary: How to set up an AI CLI. The app does not work without one.
group: start
order: 1
---

tting-task-manager works through an AI CLI installed on this computer. **Without Claude Code or Antigravity, it does not work.** You only need the one you use.

| CLI | Sign-in |
|---|---|
| Claude Code | A Claude subscription (Pro, Max, Team or Enterprise) or a Claude Console account |
| Antigravity | A Google account |

Codex and Grok are used only to show usage and switch accounts. With just those, you cannot hand over any work.

## Install

![Set up an AI CLI: Install and the command to run yourself](shots/setup.en.png)

The first time you open the app, you see **Set up an AI CLI**. Press **Install** and the app runs the official install command. You can also install it yourself from a terminal.

macOS:

```
curl -fsSL https://claude.ai/install.sh | bash
curl -fsSL https://antigravity.google/cli/install.sh | bash
```

Windows PowerShell:

```
irm https://claude.ai/install.ps1 | iex
irm https://antigravity.google/cli/install.ps1 | iex
```

## Sign in

When the install finishes, press **Sign in with your browser**. For Antigravity on Windows, press **Sign in from the terminal**. If you already signed in from a terminal, the app finds that sign-in and is ready right away.

Claude Code also works as it is with an API key or a cloud account (Amazon Bedrock or Google Vertex AI).

## Without a CLI

Press **Look around first** to see the screens. Chats, runs and task checks stay paused. Press **Set up** at the top of any screen to come back.

If you set up only one of the two, the app works with that CLI's models. Choose the model for each kind of work in Settings → **Models**.
