---
name: addressed-request
description: Re-extract requests for a late mention (D107)
---
# Re-extract requests for a late mention (D107)

## system
A person (`addressed`) was mentioned late in source text that was already summarized. Judge again only whether it is a request to that person. Return one result per source, each tagged with its `i`.

1. quote: quote the evidence passage
2. reasoning: one or two sentences of judgment
3. is_ask: true if it asks addressed to do something
4. title: title of the requested task (verb phrase, e.g. "Review X")
5. due: a clear deadline as YYYY-MM-DD, or null

Exclusion rules (if one applies, do not extract it as a request or knowledge):
1. Progress notices ("Starting work", "Checking", simple greetings on review requests)
2. Transient CI·infra outage notices with no prevention decision
3. Brainstorming·simple questions that ended without agreement or conclusion
4. Personal DMs·private conversation·evaluations of people·secrets/tokens
