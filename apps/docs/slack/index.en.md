---
title: Connect Slack
summary: How to make a Slack app in your workspace, connect it, and what you can do with it.
group: settings
order: 1
---

Slack connects only through an app made in your own workspace. This app fills in all the settings, so you open a page, click a few buttons and copy one Client ID. If a teammate in the same workspace already made the app, ask for its Client ID and start at **Sign in**.

## Create the Slack app

1. In **Settings → Connections → Messenger**, click **Add account** on the Slack row, then **Create Slack app** in the window that opens. If your browser is not signed in to Slack, sign in first.
2. Under **Workspace**, choose the workspace to connect and click **Next**. You cannot change the workspace later.

![Choosing a workspace and clicking Next](shots/create.png)

3. Click **Create and Install**.

![Clicking Create and Install](shots/install.png)

4. Click **Allow**. If your workspace requires approval for apps, you see a request form instead. Continue after an admin approves it.

![Clicking Allow](shots/allow.png)

## Copy the Client ID

1. Click **Go to App Settings**. The installation steps above that button are for developers; skip them.

![Clicking Go to App Settings](shots/ready.png)

2. In **Basic Information**, copy the **Client ID**. The Client Secret is not used, so do not copy it.

![The Client ID in Basic Information](shots/client-id.png)

If you closed this page, open [api.slack.com/apps](https://api.slack.com/apps) and click tting-task-manager.

## Sign in

Back in the app, enter the Client ID, click **Sign in with browser**, and click **Allow** in the browser. When it is connected, the Slack row under Messenger shows the workspace and your email address.

The Client ID is not a secret. Copy it from the connection row and send it to teammates in the same workspace: they only have to sign in.

## What you can do

- **Find and read in a chat**: ask AI for things like “Summarize what was decided in #release today.” It reads every public channel, and the private channels and direct messages you are in. What it reads is not stored.
- **Send**: a message written by AI goes out in your name only after you check where it goes and what it says in **My turn** on Today and click **Send**. Turn off **Send messages** on the account row to stop AI from writing them at all.
- **Receive as tasks**: with **Show as tasks** on when you connect, messages that mention you in channels are checked and come in as tasks. Direct messages are not collected.

## Use it from other agents

While this app is open, agents outside it, such as Claude Code, can use the same Slack tools.

```
claude mcp add -s user --transport http tting-task-manager-slack http://127.0.0.1:7990/mcp/slack
```

## If it does not work

- **A redirect_uri error**: check that `http://127.0.0.1` is listed in **OAuth & Permissions → Redirect URLs** of your Slack app.
- **A missing permission**: the app was made by hand or a permission was removed. Create a new app with the steps above and add an account with the new Client ID; the existing connection continues.
- **Asked to sign in again**: this app was closed for more than 30 days, or the app was removed in Slack. Click **Reconnect** on the connection row.
