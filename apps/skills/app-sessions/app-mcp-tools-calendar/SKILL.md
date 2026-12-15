---
name: app-mcp-tools-calendar
description: Calendar tool descriptions for the app MCP (list_calendars · list_calendar_events · create/update/delete_calendar_event) for CalDAV accounts (username and password, e.g. Naver Calendar) and Google Calendar · Outlook (Microsoft Graph) accounts (OAuth).
---
# Calendar tools

Reads and writes events directly on the user's calendar server. Writing works only for accounts where the user turned on "Edit calendar" in Settings → Connections; otherwise the tool fails and you should tell the user. For Google Calendar accounts, `href` is `<calendar id>/<event id>`, `etag` is the event's last-modified time, and creating without `calendar` uses the primary calendar. For Outlook accounts, `href` is the event id and `etag` is the last-modified time. Times are ISO 8601 with a time zone (`2026-12-17T10:00:00+09:00`); an all-day event uses a date (`2026-12-24`). Collected events also appear in memory search as `event` items whose `meta.href` · `meta.etag` · `meta.account` point back here.

## list_calendars
Lists calendar accounts, whether writing is allowed, and each account's calendars (`href`, `name`).

## list_calendars.args.account
Connection name from `list_accounts`. Leave empty for all calendar accounts.

## list_calendar_events
Reads events straight from the server in a time range (up to 93 days). Each item has `account`, `href`, `etag`, `uid`, `summary`, `start`, `end`, `all_day`, `location`, `attendees`.

## list_calendar_events.args.from
Range start (ISO 8601 with time zone).

## list_calendar_events.args.to
Range end (ISO 8601 with time zone).

## list_calendar_events.args.account
Connection name from `list_accounts`. Leave empty for all calendar accounts.

## create_calendar_event
Creates an event. `title` and `start` are required. Without `end`, a timed event lasts one hour and an all-day event lasts that one day.

## create_calendar_event.args.account
Connection name from `list_accounts`. Required only when more than one calendar account is connected.

## create_calendar_event.args.calendar
Calendar `href` from list_calendars. Leave empty for the account's first calendar.

## create_calendar_event.args.title
Event title.

## create_calendar_event.args.start
Start: ISO 8601 time with time zone, or a date for an all-day event.

## create_calendar_event.args.end
End, the same kind as `start`. For all-day events this is the last day (inclusive).

## create_calendar_event.args.location
Place.

## create_calendar_event.args.description
Notes.

## create_calendar_event.args.attendees
Attendee email addresses.

## update_calendar_event
Changes only the fields you pass; recurrence rules, alarms and other fields stay. Pass `etag` from when you read the event so a change made on the server in between is not overwritten.

## update_calendar_event.args.account
Connection name from `list_accounts`. Required only when more than one calendar account is connected.

## update_calendar_event.args.href
The event's `href`.

## update_calendar_event.args.etag
The `etag` you read. If the server's copy changed since, the update fails.

## update_calendar_event.args.title
New title.

## update_calendar_event.args.start
New start. If you change the start without `end`, the end moves to keep the default length.

## update_calendar_event.args.end
New end.

## update_calendar_event.args.location
New place.

## update_calendar_event.args.description
New notes.

## update_calendar_event.args.attendees
Replaces the whole attendee list.

## delete_calendar_event
Deletes an event (the whole series for a recurring event).

## delete_calendar_event.args.account
Connection name from `list_accounts`. Required only when more than one calendar account is connected.

## delete_calendar_event.args.href
The event's `href`.

## delete_calendar_event.args.etag
The `etag` you read. If the server's copy changed since, nothing is deleted.
