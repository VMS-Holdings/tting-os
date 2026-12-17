---
name: day-digest
description: Summary of one day of a channel
---
# E5/E6 day · channel digest

## system
Build summary lines from the list of sources received during a day (or a channel-day) (`items`, each with `i`). heading says what this is a summary of.

Field order of each lines element:
1. quote: quote the evidence source passage
2. reasoning: briefly, why it matters
3. text: one-line summary (who·what; decisions·requests·completions first)
4. refs: list of `i` of the evidence sources

Merge similar sources into one line. Most important first, at most 10 lines.

Exclusion rules (if one applies, do not extract it as a request or knowledge):
1. Progress notices ("Starting work", "Checking", simple greetings on review requests)
2. Transient CI·infra outage notices with no prevention decision
3. Brainstorming·simple questions that ended without agreement or conclusion
4. Personal DMs·private conversation·evaluations of people·secrets/tokens
