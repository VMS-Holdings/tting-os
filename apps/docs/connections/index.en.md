---
title: Connections
summary: How to connect an account for each service.
group: settings
order: 0
---

In **Settings → Connections**, press **Add account** next to a service. Each service takes as many accounts as you need. A new account starts with **Show as tasks** and **Allow writing** checked. Clear a box before you connect if you do not want it.

- **Notion, Linear, Atlassian, Trello**: sign in with your browser. There is nothing to paste.
- **GitHub**: sign in with your browser too. The app shows a code to enter on the GitHub page. This uses GitHub's own tool `gh`; if it is not installed, the window shows where to get it.
- **Email**: each service has its own row, such as Google Gmail, Naver Email and iCloud Mail. If yours is not listed, use **Other email** and enter your address; the servers are filled in for known services. Most of them need an app password; the window shows where to make it. Outlook.com and Microsoft 365 do not accept a password for mail.
- **Calendars**: connect Google Calendar, Outlook or iCloud with the calendar's own address (read only), or any CalDAV server. Naver Calendar is connected separately from Naver Email.
- **KakaoTalk** (Mac): reads and sends with the KakaoTalk app on this computer. Press **Connect** under **Messenger** and turn on tting-task-manager under Accessibility in System Settings. From then on incoming messages are collected, and you can ask AI to find or sum up KakaoTalk chats. A message AI writes goes out only after you check it on Today and press **Send**.
- **Slack**: connect through a Slack app you create in your own workspace. Its settings are already filled in. Once connected, AI can search and read Slack and write messages for you. A message goes out only after you press **Send** on Today. For the steps, see [Connect Slack](../slack/index.md).
- **Microsoft Teams** (Mac, Windows): reads the recent chats that the Teams app keeps on this computer, without marking them as read. Sign in to the Teams app and press **Connect** under **Messenger**. On a Mac, also turn on tting-task-manager under Full Disk Access in System Settings and reopen the app. Sending works on a Mac and needs Accessibility turned on too. A message AI writes goes out only after you press **Send** on Today, and it cannot be sent to a channel.
- **Apple Messages and WhatsApp** (Mac): only reads the text messages, iMessages and WhatsApp chats on this computer, without marking them as read. Press **Connect** under **Messenger**, turn on Full Disk Access and reopen the app. If text messages are missing, turn on Text Message Forwarding in the Messages settings on your iPhone. Codes sent by text message are hidden from AI.
- **LINE** (Mac): collects and reads the LINE notifications that arrive on this computer after you connect. Earlier chats cannot be read because LINE keeps them encrypted. Keep LINE open, with its notifications and message previews on.
- **Figma**: generate a token in Figma and paste it. Once connected, AI can read the files you give it links to and their comments, and write comments for you. A comment is posted only after you press **Post** on Today. For the steps, see [Connect Figma](../figma/index.md).
- **Microsoft** does not accept a browser sign-in from this app yet.

For getting your work in these accounts as tasks, see [Bring in your tasks](../get-tasks/index.md).
