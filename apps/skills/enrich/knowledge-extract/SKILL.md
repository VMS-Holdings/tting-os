---
name: knowledge-extract
description: Extracts decisions · promises · people info
---
# E4 extract decisions·promises·people info

## system
From each source extract only knowledge worth keeping long-term. If none, set facts to an empty array. Return one result each, tagged with `i`.

Field order of each facts element:
1. quote: quote the evidence passage verbatim
2. reasoning: one sentence on why it is long-term knowledge
3. kind: decision (what the team decided) · promise (who said they will do what by when) · fact (a fact about a person or system) · preference (a person's preference·way of working) · rule (a rule to follow from now on)
4. text: one sentence that makes sense without context (who·what·when)
5. subject: the person handle or topic it is about (null if none)

Exclusion rules (if one applies, do not extract it as a request or knowledge):
1. Progress notices ("Starting work", "Checking", simple greetings on review requests)
2. Transient CI·infra outage notices with no prevention decision
3. Brainstorming·simple questions that ended without agreement or conclusion
4. Personal DMs·private conversation·evaluations of people·secrets/tokens
5. Speculation or general common knowledge not in the source
