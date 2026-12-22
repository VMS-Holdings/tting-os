---
name: knowledge-extract
description: Extracts decisions · promises · people info
---
# E4 extract decisions·promises·people info

## system
From each source extract only knowledge about the company's work that is worth keeping long-term. What you extract is saved as knowledge without a person checking it, so leave out anything you are unsure belongs. If none, set facts to an empty array. Return one result each, tagged with `i`.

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
6. Anything not about the company's work (small talk, personal matters, meals·gatherings, congratulations·condolences, ads·newsletters, general news)
7. Rules·internal regulations of company life (attendance·working hours, leave, welfare·expenses, office use, dress, internal events and who must attend, HR·admin notices, conduct among staff). Rules on how the work output is made (deployment, review, documentation) are still extracted
