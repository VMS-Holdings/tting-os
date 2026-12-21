---
title: Connect Figma
summary: How to generate a token in Figma, connect it, and what you can do with it.
group: settings
order: 2
---

Figma connects with a token you generate in your own account. A token works for up to 90 days, and the app tells you a week before it ends.

## Generate a token

1. In **Settings → Connections**, click **Add account** on the Figma row, then **Open Figma** in the window that opens.
2. In Figma, click your name at the top left and choose **Settings**.

![Clicking your name and choosing Settings](shots/settings.png)

3. In the **Security** tab, under **Personal access tokens**, click **Generate new token**.

![Clicking Generate new token in the Security tab](shots/security.png)

4. Enter a name, choose **90 days**, and select these five permissions.
   - `current_user:read`
   - `file_comments:read`
   - `file_comments:write`
   - `file_content:read`
   - `file_metadata:read`

![Choosing the name, expiration and permissions](shots/generate.png)

5. Click **Generate token**, then **Copy this token** in the box that appears. The token is shown only once. If you miss it, generate another one.

![Copying the token](shots/copy.png)

## Connect

Back in the app, paste the token and click **Check & save**. When it is connected, the Figma row shows your name and email address.

A token is like a password, so do not send it to anyone. This app keeps it encrypted on this computer only.

## What you can do

- **Read screens**: give AI a Figma link and ask for things like “Build this screen in code.” It reads sizes, spacing, colors, fonts and text, and downloads images and icons to this computer.
- **Read comments**: ask for things like “Summarize the unresolved comments in this file.”
- **Post comments**: a comment written by AI is posted in your name only after you check where it goes and what it says in **My turn** on Today and click **Post**. Turn off **Post comments** on the account row to stop AI from writing them at all.
- **Receive as tasks**: with **Show as tasks** on when you connect, comments that mention you in Figma files linked on Slack, Linear, or mail are checked and come in as tasks. The app finds the files.

Figma has no way to find a file by name, so you need to give a link. AI cannot draw or change designs.

## Use it from other agents

While this app is open, agents outside it, such as Claude Code, can use the same Figma tools.

```
claude mcp add -s user --transport http tting-task-manager-figma http://127.0.0.1:7990/mcp/figma
```

## If it does not work

- **The token expires soon**: generate a new token with the steps above, then choose **Change…** in the menu of the connection row and enter it. The existing connection continues.
- **A missing permission**: generate a new token with all five permissions and enter it.
- **The request limit**: Figma limits how often files can be read for each seat. View and Collab seats get up to 20 reads a month; Dev and Full seats get at least 10 a minute.
