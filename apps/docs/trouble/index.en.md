---
title: When something goes wrong
summary: When the app does not open, a CLI is not found, or tasks do not come in.
group: settings
order: 4
---

## The app does not open the first time

- **macOS**: in System Settings → Privacy & Security, press **Open Anyway**. The app is not notarized by Apple yet, so it is blocked once. Installing from Terminal with `curl -fsSL https://task-manager.tting.ai/install.sh | bash` skips the block.
- **Windows**: in the “Windows protected your PC” window, press **More info** and then **Run anyway**. The installer is not signed yet.

## You installed a CLI, but the app does not find it

- Run `claude --version` or `agy --version` in a terminal. If no version appears, the install did not finish.
- If a version appears but the app does not find it, quit the app and open it again.
- The Windows app cannot use a CLI installed inside WSL. Install it from PowerShell.

## AI does not answer

- If you see **Set up** at the top of the screen, there is no CLI or it is signed out. Press it and finish the setup.
- Point at the **AI usage** rings at the top to see whether a limit is used up. If it is, wait until it resets or switch to another account in Settings → **Models**.

## A service does not connect

- When connecting fails, the reason shows in red on that service's row in Settings → Connections. Press **Retry** to start over.
- If you do not finish signing in in the browser within 15 minutes, the app stops waiting. Press **Retry**.
- If the browser does not open, press **Open browser again** on that row.

## Tasks do not come in

- Under **Task MCP** in Settings → Connections, check that the account is on and when it was last read. Press **Read now** to read right away.
- If it says **Sign in again**, the connection was lost. Press **Reconnect** and reading goes on.
- Notion looks for notifications every 5 minutes, and takes several rounds when you have many pages. **Read now** looks right away.

## If it still does not work

Settings → **Diagnostics** shows what is blocked. Tell AI “this is broken” and it passes your report to the team.
