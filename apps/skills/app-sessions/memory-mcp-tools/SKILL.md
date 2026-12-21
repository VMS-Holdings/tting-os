---
name: memory-mcp-tools
description: Descriptions of the 16 read-only tting-task-manager-memory MCP tools (memory server :7891)
---
# Memory MCP tools

Only reads collected sources (Slack · KakaoTalk · Microsoft Teams · LINE · GitHub · Linear · Notion · calendar · mail notifications) and activities·requests·topics. There are no write tools.
1:1·group DMs are not stored, so they cannot be found. The exceptions are KakaoTalk, Microsoft Teams and LINE, whose messages are stored once the user connects them. List tools accept `limit` (default 30, max 100).

## search_items
Finds sources by partial match in title·body·summary. Each result has id · kind · source · title · summary · beginning of body · url.

## search_items.args.q
Words to find (partial match)

## search_items.args.kind
Narrow by source kind (issue · commit · message · doc · event · mail · project · person · topic · task)

## search_items.args.source
Narrow by origin (slack · kakaotalk · teams · line · github · linear · notion · calendar · mail · agent · roster)

## search_items.args.limit
Maximum count (default 30, max 100)

## get_item
Reads one source together with its links (links)·posts in the same thread·links in the body (link_refs). Also accepts the source url instead of id.

## get_item.args.id
Source id or url

## list_activities
Shows activities per person·date (posting · opening PRs · commits · doc edits · meetings, etc.), newest first.

## list_activities.args.person
Person id or handle

## list_activities.args.day
Date YYYY-MM-DD (one day in Korea time)

## list_activities.args.verb
Activity kind (post · open · update · commit · edit · meeting · notice · review_requested · assigned · handoff)

## list_activities.args.target
Only activities this person received (review requests · assignments, etc.). Person id · handle or `me`. If given, returns oldest first in `seq` order.

## list_activities.args.after
Activities after this `seq` (cursor). Pass the response's `next` to the next call. If given, returns oldest first.

## list_activities.args.limit
Maximum count (default 30, max 100)

## list_open_asks
Request (ask) tasks still open. One per thread. Includes requester · recipient · source · deadline.

## list_open_asks.args.person
Only those this person requested or received (id or handle)

## list_open_asks.args.limit
Maximum count (default 30, max 100)

## get_thread
Reads the posts of one thread in time order. Also includes open requests and watch state.

## get_thread.args.key
Thread key (`slack:<channel>:<ts>` · `github:<repo>#<n>` · `linear:<key>`) or a source id in that thread

## get_thread.args.limit
Maximum number of posts (default 30, max 100)

## list_people
Shows roster people and their per-source account mappings (identities).

## list_people.args.q
Partial match on name·handle

## list_people.args.limit
Maximum count (default 30, max 100)

## get_person
One person: account mappings · linked sources (authored · assigned · mentioned · attended · review requested) · recent activity · open requests.

## get_person.args.person
Person id or handle

## get_person.args.limit
Maximum count per list (default 30, max 100)

## list_topics
Topic list with attached source counts · summaries.

## list_topics.args.limit
Maximum count (default 30, max 100)

## get_topic
One topic: summary · claims that passed the grounding check · attached sources (rules + what people added and removed).

## get_topic.args.topic
Topic id or slug

## get_topic.args.limit
Maximum number of attached sources (default 30, max 100)

## list_projects
Projects (Linear projects, etc.) and attached source counts.

## list_projects.args.limit
Maximum count (default 30, max 100)

## search_channel_messages
Shows posts of one Slack channel, newest first (can narrow by words).

## search_channel_messages.args.channel
Channel id or name (`#` optional)

## search_channel_messages.args.q
Partial match on body

## search_channel_messages.args.limit
Maximum count (default 30, max 100)

## list_recent_changes
Sources newly added or changed within the last few hours.

## list_recent_changes.args.hours
How many hours back (default 24, max 720)

## list_recent_changes.args.kind
Narrow by source kind

## list_recent_changes.args.limit
Maximum count (default 30, max 100)

## get_day_digest
Day summary: counts of sources received that day per kind · requests created · summary files in the vault's `episodic/day/<date>/` (digest.md · channel-*.md).

## get_day_digest.args.day
Date YYYY-MM-DD (today if omitted, Korea time)

## list_watched_threads
Slack threads being watched while waiting for an answer (threads I wrote or was called in, for a few days after the last reply).

## list_watched_threads.args.active_only
Only those not yet expired (default true)

## list_watched_threads.args.limit
Maximum count (default 30, max 100)

## get_collect_status
Collection·enrichment status: source counts per kind · activity counts · enrichment backlog · cursor and last result per subscription · recent collection/enrichment rounds and cost.

## list_subscriptions
Collection subscriptions (per account · person · channel) with cursors · last sync result.

## list_subscriptions.args.source
Narrow by origin

## list_subscriptions.args.limit
Maximum count (default 30, max 100)
