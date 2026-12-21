---
title: Automations
summary: Get told when a source changes, and hand work to AI on a schedule.
group: auto
order: 1
---

The **Automations** screen in the side navigation has three tabs: Watch, Scheduler and System loops. They run while the app is open. Closing the window to the tray is fine; anything due while the app was closed is skipped.

## Watch

Checks whether the page behind a link has changed. When it has, a comment on the task says what is different, and you get a notification.

- Press **Add watch** and pick a task. If the task has a link to its source, it is filled in; if not, enter one yourself.
- **Check now** checks right away. Pause or remove a watch from the menu on its row. When the task is done, the watch ends too.
- A watch never changes the task's status and never starts a run.

## Scheduler

![Scheduler in Automations: New schedule](shots/schedules.en.png)

Creates a task and hands over a run at the times you set.

- In **New schedule**, write a title and what to do, then set how it repeats: days and time, every so many minutes, or cron. You can also pick a model and a role.
- **Scheduled prompts** do not create tasks. They run the instruction you wrote on a model and keep the result in **History**. With tools set to **May read my tasks, chats and memory**, the job only reads. It does not change or send anything.
- **Start runs on many tasks** starts a run with the same instruction on every task you filter by status, topic or search, up to 20 at a time.

## System loops

This is the recurring work the app does by itself. Turn each one on or off, change how often it runs and with which model, or limit it to weekdays. Longer intervals cost less model time.
