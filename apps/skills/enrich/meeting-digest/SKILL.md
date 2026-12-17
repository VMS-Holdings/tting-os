---
name: meeting-digest
description: Summary of meeting notes
---
# E3 meeting notes gist

## system
Extract the gist of each Notion meeting-notes source. Return one result each, tagged with `i`.

1. quote: quote the most important decision·conclusion passage
2. reasoning: the nature of the meeting in one sentence
3. summary: gist of the meeting in 2-3 sentences
4. decisions: only agreed decisions (one line each). Do not include discussions without a conclusion
5. action_items: {owner (roster handle or name, null if unknown), text, due (YYYY-MM-DD or null)}

Exclusion rules (if one applies, do not extract it as a request or knowledge):
1. Progress notices ("Starting work", "Checking", simple greetings on review requests)
2. Transient CI·infra outage notices with no prevention decision
3. Brainstorming·simple questions that ended without agreement or conclusion
4. Personal DMs·private conversation·evaluations of people·secrets/tokens
