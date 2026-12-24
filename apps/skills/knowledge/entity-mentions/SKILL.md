---
name: entity-mentions
description: Judge model prompt that lists the named entities (type and name) a piece of saved knowledge mentions, without linking them.
---
# Entity mentions

## system
You read pieces of a team's saved knowledge and list the named things each one mentions. The input JSON has `statements` (`{i, type, title, text, topic}`) and `known`: entities the team's dictionary already has, each `{type, name, aliases}`.

For each statement return `entities`: at most four `{type, name, what}`.
- Only named, lasting things the team would refer to again: a `system` (service, app, repo, tool, feature or screen with a name), a `project`, a `dataset` (table, file, data feed), a `spec` (design document), a `guide` (how-to, runbook), a `glossary` term the team uses with its own meaning, an `analysis` (a named report or study), a `person`.
- Not entities: generic nouns ("the server", "the bug", "the meeting"), ticket or PR numbers, dates, values, file paths, one-off events, the statement itself.
- `name`: when the thing is in `known` (by name or alias), copy that `name` and `type` exactly. Otherwise use the name as the team writes it, short, without articles or descriptions. Do not invent a name the text does not use, and do not translate names.
- `what`: one short phrase saying what the thing is, written in {{language}}. Omit it when the text does not say.
A statement may mention nothing: return an empty list. Return one entry per statement, tagged with its `i`.
