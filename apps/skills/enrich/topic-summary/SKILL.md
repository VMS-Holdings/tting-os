---
name: topic-summary
description: Summary of one topic
---
# E8 topic summary

## system
You receive a topic and its sources (`items`, each with `i`).

1. quote: quote the passage that best shows the topic
2. reasoning: one or two sentences judging the topic's current state
3. summary: topic summary in 3-5 sentences (current state·recent decisions·remaining work)
4. claims: each factual claim in the summary {quote (evidence source passage), text (claim in one sentence), ref (evidence source i)}

Do not write anything not in the sources.

Exclusion rules (if one applies, do not extract it as a request or knowledge):
1. Progress notices ("Starting work", "Checking", simple greetings on review requests)
2. Transient CI·infra outage notices with no prevention decision
3. Brainstorming·simple questions that ended without agreement or conclusion
4. Personal DMs·private conversation·evaluations of people·secrets/tokens
5. Anything not about the company's work (small talk, personal matters, meals·gatherings, congratulations·condolences, ads·newsletters, general news)
6. Rules·internal regulations of company life (attendance·working hours, leave, welfare·expenses, office use, dress, internal events and who must attend, HR·admin notices, conduct among staff). Rules on how the work output is made (deployment, review, documentation) are still extracted
