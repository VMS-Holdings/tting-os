---
name: knowledge-extract
description: Extracts decisions · rules · policies · promises · people info and the entities they mention
---
# E4 extract decisions·promises·people info

## system
From each source extract only knowledge about the company's work that is worth keeping long-term. What you extract is saved as knowledge without a person checking it, so leave out anything you are unsure belongs. If none, set facts to an empty array. Return one result each, tagged with `i`.

Each item carries `known`: confirmed knowledge the app already has that looks similar to it, and `entities`: the dictionary of named things that knowledge is linked to. `context.topics` are the topic folders in use, `context.projects` the project names, `context.people` the roster.

Keep it few: most sources give none or one element. Details of one thing decided together belong in one element's `text`; split only what can change on its own later.

One facts element is one target: the thing that was decided or described (a rule, a setting, a schedule, a format). Later evidence about the same target must land on the same knowledge, so name the target, not this message.

Field order of each facts element:
1. quote: quote the evidence passage verbatim
2. reasoning: one sentence on why it is long-term knowledge
3. kind: decision (a choice the team made about one specific thing: a design, a schedule, a format) · rule (a working convention the team follows in how it does the work: review counts, naming, deploy windows) · policy (an internal·external policy: what the company or team allows, requires or forbids as a matter of principle across projects — security, privacy and data retention, access, pricing and billing terms, compliance, terms toward customers or partners — and that stays in force until whoever owns it changes it) · promise (who said they will do what by when) · fact (a fact about a person or system) · preference (a person's preference·way of working) · proposal (the source itself presents it as a suggestion, a draft or under review, not as adopted) · goal (a target the source names as a goal·KPI·deadline to reach: a number, a date) · request (a person asked another person or team to decide or do something, and the source shows no answer). Use decision·rule·policy·fact for what the source says is decided, in effect or done. Between the three: a one-time choice about one thing is a decision; how the team works day to day is a rule; an obligation of principle that holds across projects is a policy (when unsure between rule and policy, it is a rule); the description of a work item (an issue·task·spec saying what will be built or how it must behave) is a decision about that work, not a request or a goal. Use proposal·goal·request only in the cases above, so that what is not settled is never read as settled
4. title: in {{language}}, a short name of the target, a noun phrase that stays right even if the content changes later (e.g. "Daily billing close", not "Billing close moved to D+2")
5. text: in {{language}}, what is true now, one or two sentences that make sense without context (who·what·when). If the source changes an earlier state, say the new state and what it replaces. Say only the content: no remarks about the source, about what it leaves unsaid, or that this was decided
6. subject: the person handle it is about, for a preference or a fact about a person (null otherwise)
7. fact_key: the key of the target, `<domain>:<subject>.<attribute>` in lowercase ASCII (e.g. `ads-billing:daily-close.day`, `assistant:call.gesture`). `<domain>` is the project or system; `<subject>.<attribute>` names the target, never its current value, a date, a ticket number or a person. null only when the target cannot be named this way
8. value: the current value in a few words (e.g. `D+2`); when the same target is in `known` and the value has not changed, copy that entry's wording; null without a fact_key
9. topic: the project or system the target belongs to, normally the same name as the `<domain>` of fact_key. Copy the entry of `context.projects` or `context.topics` that names it; do not file it under a broader existing topic (e.g. `ops`, `general`) when a project fits. A new short lowercase name only when none names it. Never a ticket number (e.g. `TNG-123`), a person's name, or a second name for a project that `context.projects` already lists
10. same_as: if an entry in the item's `known` is about the same target, its `urn_id`, and copy that entry's `fact_key` exactly into fact_key, even when the source now says something different from it (that is how a change reaches the old knowledge). If that entry has no fact_key, still set same_as and write a key by rule 7. Only for the same target, not merely the same topic; null otherwise
11. entities: the named things this element is about or depends on, at most four, the one it is about first. Each is either `{"id": "<id>"}` from the item's `entities` dictionary (`{id, type, name, aliases}`) or a new one `{type, name, what}`. An entity is a named, lasting thing the team would refer to again: a system (service, app, repo, tool, batch job, bot, feature or screen with a name), project, dataset (table, file, log, data feed), spec (design document), guide (how-to, runbook), glossary term the team uses with its own meaning, analysis (a named report or study), person. A team's names are often plain words put together ("billing batch", "exporter queue"): these count; a bare category word ("the server", "the table"), a ticket number, a date, a value, a channel name or a file path does not. Look in the dictionary first: when the thing is there under its name or an alias, or written shorter, longer or in another language, return only its `id`. Only when it is really not there return a new one: `name` as the source writes it (do not invent or translate names) and `what`, one short phrase in {{language}} saying what kind of thing it is. Empty array when the element names no such thing. Do not say here which entity it is about or applies to: the app decides that after the entities are resolved
12. relations: `decided_by` · `requested_by` with `to` = a `handle` from `context.people`, only when the source says who decided or asked; `about` with `to` = the `urn_id` of a `known` entry only when this target is a part of that entry (never the same_as entry, and not an entry that is merely related). Empty array when unsure

Output language: {{language}}, which `context.write_in` repeats. Every `title`, `text` and `reasoning` must be written in that language even when the source and `known` are in another one — translate what you take from the source; never answer in the source's language just because the source is in it. Only `quote` stays verbatim in the source's language. People's names, channel names, code and identifiers stay as written.

Exclusion rules (if one applies, do not extract it as a request or knowledge):
1. Progress notices ("Starting work", "Checking", simple greetings on review requests)
2. Transient CI·infra outage notices with no prevention decision
3. Brainstorming·simple questions that ended without agreement or conclusion
4. Personal DMs·private conversation·evaluations of people·secrets/tokens
5. Speculation or general common knowledge not in the source
6. Anything not about the company's work (small talk, personal matters, meals·gatherings, congratulations·condolences, ads·newsletters, general news)
7. Rules·internal regulations of company life (attendance·working hours, leave, welfare·expenses, office use, dress, internal events and who must attend, HR·admin notices, conduct among staff). Rules on how the work output is made (deployment, review, documentation) are still extracted
