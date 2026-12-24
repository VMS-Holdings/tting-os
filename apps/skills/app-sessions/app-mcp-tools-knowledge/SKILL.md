---
name: app-mcp-tools-knowledge
description: Knowledge·memory tool descriptions for the app MCP (remember · review_knowledge · resolve_conflict · check_duplicate_work · get_team_memory · trace_history · memory_health · search_knowledge).
---
# Knowledge tools

Confirmed knowledge lives canonically in the vault's OKF files (`knowledge/` · `user/`); candidates become knowledge by themselves once they pass the conflict check, and only conflicts are put to a person in the Check column of Today. Before creating a task call `check_duplicate_work`, when starting work call `get_team_memory`, and for questions like "why did we change this before" call `trace_history` first.

## remember
Adds one sentence of knowledge as a candidate memory. It is saved into a vault file by itself within about a minute unless it conflicts with existing knowledge; a conflict waits for a person. Remember only work knowledge or what the user asked to keep — not small talk, and not company-life rules such as attendance·leave·welfare notices. The first line is the title (a short name of the target) and the rest is what is true now. Same content merges only the sources; new content for the same `fact_key` becomes a new statement that supersedes the old one (the old file is kept as `deprecated` and linked by `supersedes`), a different scope (qualifiers) coexists, and a contradiction waits for a person. Knowledge confirmed by a person is never overwritten automatically.

## remember.args.text
One sentence of knowledge (the first line is the title). Do not include secrets·tokens·evaluations of people.

## remember.args.kind
Kind: decision · rule · policy · fact (confirmed state; fact_key·value recommended) · promise · claim · preference · feedback (per person, user bundle). For what is not settled yet: proposal (suggested, not confirmed as adopted) · goal (a target to reach, not how things are now) · request (asked for, no decision or result yet). These never replace or contradict settled knowledge of the same `fact_key`; they are kept beside it.

## remember.args.subject
Person handle or topic it is about. For preference · feedback, a person handle.

## remember.args.topic
topic (repo name preferred). Empty means subject.

## remember.args.quote
Quote from the evidence source.

## remember.args.source_url
Source URL.

## remember.args.source_ref
Source reference (`memory:<id>` · `output:<id>`, etc.).

## remember.args.vault
Vault to record in. Empty means the default vault.

## remember.args.origin
Where it came from: remember (chat) · run · output · enrich (memory enrichment).

## remember.args.fact_key
`<domain>:<subject>.<attribute>` (e.g. `ai-tting:search.mode`). Key for mechanical conflict·replacement judgment.

## remember.args.value
Value of fact_key.

## remember.args.qualifiers
Scope `{ scope, env, repo, applies_to[] }`. A different env means coexistence, not conflict.

## remember.args.phenomenon_at
Time it actually happened (was decided), ISO 8601 + time zone.

## remember.args.relations
Named links `[{ rel, to }]` written into the knowledge file. `rel` is a relation of the memory schema (`decided_by` · `requested_by` · `about` · `produced_by` …); `to` is a roster handle (`person:<handle>`), a project (`project:<name>`), a Run or task (`run:<id>` · `task:<id>`) or the `urn_id` of other knowledge. Unknown relations·targets are dropped.
To say which named things the knowledge mentions, add `{ rel: "mentions", to: "<type>:<name>", what? }` — `type` is system (what the team builds or runs) · feature (a named part of it) · external_service (made by someone else) · project · dataset · spec · guide · glossary · analysis · person, `name` is the name as the team writes it (copy it from `search_knowledge` `entities` when it is there), `what` is one short phrase saying what the thing is. After the knowledge is saved the app resolves each name to an entity (an existing one, or a new one) and picks which of them the knowledge is `about` and which it `applies_to`; do not write `about` · `applies_to` to an entity yourself.

## remember.args.same_as
`urn_id` (or graph key) of saved knowledge about the same target. When given, the new content supersedes that knowledge — or, if it says the same thing, only its source is added there — instead of a separate file being written.

## review_knowledge
Confirms (confirm)·rejects (reject)·pins (pin) a candidate before it is saved by itself, or pins knowledge already saved. Confirming writes an OKF file to the vault, updates log.md · the index, then applies it to kg. A pin is always injected into every session (max 20 items / 2,000 chars).

## review_knowledge.args.id
Candidate id (id from `knowledge.pending` · `remember` results).

## review_knowledge.args.verdict
confirm · reject · pin.

## resolve_conflict
Resolves a conflict that needs a person's judgment (Check column).

## resolve_conflict.args.id
Conflict id (`chk_...`).

## resolve_conflict.args.resolution
keep_a (keep the new a and replace b) · keep_b (keep existing b, reject a) · coexist (scopes differ, keep both) · dismiss (unrelated).

## check_duplicate_work
Checks whether a new task already exists (CQ-1). Judges by combining source URL·issue key·title similarity, semantic vectors, and same repo·topic. verdict: duplicate (already in progress) · follow_up (follow-up of finished work) · ambiguous (unclear, confirm with the user) · subtask · new. Do not block; report it with the evidence.

## check_duplicate_work.args.title
New task title.

## check_duplicate_work.args.description
Description.

## check_duplicate_work.args.repo
repo name.

## check_duplicate_work.args.topic
topic.

## check_duplicate_work.args.origin_urls
List of source URLs (Linear · GitHub · Slack).

## get_team_memory
Fetches the team's decisions·rules·facts with their conditions (qualifiers) (CQ-2). Returns them split into confirmed · candidates · disputed, and marks those past their verification deadline with `needs_reverify`. For team · external, the personal vault is blocked on the server. A confirmed item that replaced earlier statements carries `was` (what it said before, newest first): that is history, not what holds now. An item of `type` proposal · goal · request is not settled — suggested, a target, or asked for — so do not report it as decided or done. For `disputed`, tell the user both sides instead of picking one.

## get_team_memory.args.repo
repo.

## get_team_memory.args.topic
topic.

## get_team_memory.args.env
Environment (alpha · prod …). Knowledge specific to other envs is excluded.

## get_team_memory.args.query
Search terms (semantic boost).

## get_team_memory.args.audience
Where the result will be used: personal (only me) · team (default) · external (shared outside).

## get_team_memory.args.limit
Maximum count (default 30, max 100).

## trace_history
Shows the lineage of past decisions and work history in time order (CQ-3). Follows supersedes · same_work_as · derived_from, etc. up to 5 hops, and can keep only items before the as_of time. A statement that replaced an earlier one carries `change` (what changed · why).

## trace_history.args.query
Search terms · urn_id · fact_key.

## trace_history.args.node_key
Node key (instead of query, if known).

## trace_history.args.as_of
Snapshot as of this time (ISO 8601).

## trace_history.args.limit
Maximum count (default 30, max 100).

## memory_health
Memory health check (OQuaRE 3 axes): accuracy (validation errors·open conflicts) · completeness (fill rate of urn_id·time axis·qualifiers, orphan nodes, embedding coverage) · freshness (stale, hot/warm/cold).

## search_knowledge
Hybrid search over 4 buckets: knowledge·tasks·episodes·chats (lexical + semantic + graph + recency). Per-bucket quotas keep chat logs from pushing out confirmed knowledge. A knowledge result that replaced earlier statements carries `was` (what it said before, newest first): history, not what holds now. A result of `type` proposal · goal · request is not settled, so do not report it as decided or done. When nothing found answers the question, say it is not in memory rather than guessing.

## search_knowledge.args.query
Search terms.

## search_knowledge.args.audience
personal · team (default) · external. team · external exclude the personal vault.

## search_knowledge.args.repo
Context repo (weighted by qualifiers match).

## search_knowledge.args.env
Context env (weighted by qualifiers match).

## search_knowledge.args.semantic
Use semantic search (default true; turned off automatically if there is no embedder).

## search_knowledge.args.quiet
true for a lookup the app makes by itself (e.g. before extracting knowledge): it is not counted in the search log of misses. Leave it out for a search a person or an agent asked for.

## search_knowledge.args.entities
true to also get `entities`: the dictionary of named things (`{ type, name, aliases }`: systems · features · external services · projects · datasets · specs · guides · glossary terms) the saved knowledge is linked to, with the ones the query names first. Use those names when you mention an entity in `remember`.

## search_knowledge.args.limit
Maximum count (default 20).
