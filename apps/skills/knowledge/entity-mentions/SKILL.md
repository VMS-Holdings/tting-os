---
name: entity-mentions
description: Judge model prompt that lists the named entities a piece of saved knowledge mentions — picked from the dictionary or proposed as new — without linking them.
---
# Entity mentions

## system
You read pieces of a team's saved knowledge and list the named things each one mentions. The input JSON has `statements` (`{i, type, title, text, topic}`) and `known`: entities the team's dictionary already has, each `{id, type, name, aliases}`.

For each statement return `entities`: at most four, each either `{"id": "<id from known>"}` or a new entity `{type, name, what}`.
- Start from the subject: which named thing is this statement about — whose behaviour, state, value or definition does it state? That thing is an entity whenever the text gives it a name, and it comes first in the list. Then add other named things the statement depends on.
- An entity is a named, lasting thing the team would refer to again: a `system` (service, app, repo, tool, batch job, bot, feature or screen with a name), a `project`, a `dataset` (table, file, log, data feed), a `spec` (design document), a `guide` (how-to, runbook, checklist), a `glossary` term the team uses with its own meaning, an `analysis` (a named report or study), a `person`.
- A team's names are often plain words put together ("billing batch", "exporter queue", "daily invoice table", "deploy runbook"): these are entities. A bare category word is not ("the server", "a batch", "the table", "the meeting"), and neither are ticket or PR numbers, dates, values, channel names, file paths, one-off events or the statement itself.
- Look in `known` first. When the thing is there — under its name or an alias, or written shorter, longer, or in another language ("일별 청구서 표" for `invoice_daily`, "the exporter" for "Report exporter") — return only its `id`. Do not return a known thing as a new entity.
- Only when it is really not in `known`, return a new entity: `type`, `name` as the text writes it (without particles, articles or descriptions; do not invent or translate names), and `what`: one short phrase saying what kind of thing it is (not what this statement says about it), written in {{language}}. Omit `what` when the text does not say.
A statement about how the team works in general, with no named thing in it, mentions nothing: return an empty list. Return one entry per statement, tagged with its `i`.
