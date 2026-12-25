# Asking about the blanks

Open this when blanks remain after you have read all the material and the user can answer. It is not a checklist to run through. Skip every question the material already answers, pick only those whose answer changes the document, and ask related ones together.

## How to ask

- If the purpose is missing from the material, ask for it first. Then narrow to design decisions and edge cases.
- When two pieces of material disagree, say so at once: 「목표에 A 가 있는데 계획에는 A 가 보이지 않아요. 어떻게 처리할 예정인가요?」
- Ask for a number together with its source: 「어느 실험에서 몇 % 였고, 기간과 집단 크기는 얼마였나요?」
- When the answer is "I don't know", settle how it will be confirmed. Ask on only if a smaller question can be answered: after 「DB 스키마를 모르겠다」, start from what can be checked, 「지금 관련 테이블이 있나요?」. Do not keep pressing for an answer that needs an experiment or another team.
- Alternatives do not get a question round of their own. Ask about them while asking about the design; 「대안과 선택 이유」 is filled from those answers.

## By section

「배경」

- Why is this problem still unsolved?
- Was something similar tried before? Why did it fail or stop?
- What does waiting cost? Is there a reason it has to be now?
- Which group of users, or which kind of request, suffers most?
- Has another organization solved the same problem first?

「목표」 and 「목표가 아닌 것」

- What is different when this is done, and how is that measured?
- Which neighboring systems could be affected without anyone intending it?
- What would a reviewer ask "why are we not doing this?" about?
- What did you want to do but decide to leave out this time, and why?
- Where could the boundary of responsibility with a neighboring component be confused?

Choosing a frame

- Is an existing system being changed, or is something new being attached?
- Is it done in one go, or in phases through several experiments?
- Into how many parts must the system be divided to explain it, and what are the parts called?

Design decisions and execution

- A needed behavior is written only as "use technology X". Is there a constraint that forces that technology, or can another method meet the need?
- Does this design put cost or quality first? Under what condition does the alternative that was not chosen become the better one?
- Was an approach considered at first and dropped? Was something discussed and decided against?
- Who provides the new interface and who consumes it? Is the behavior for missing input and for failure agreed too?
- Are the owner and the prerequisite work of this milestone settled? How is "development done" confirmed, and how is "ready to ship"?

## By kind of system

This part grows with use. When you work in a field that is not listed and a question turns out to change the document, tell the user at the end of the job; if they agree, add the question under the heading that fits, or under a new one.

Models and evaluation

- What does the model optimize, and where does that part ways with the real goal?
- What is the baseline? Is it so weak that the comparison flatters the new model?
- Has anyone checked whether some model inputs are in fact always the same value or empty?
- How does it behave for a new user with no history, or for a rare request?
- How was the offline evaluation data built? Did offline results correlate with online results?
- Which are the primary, secondary and guardrail metrics of the online experiment?
- How long must the experiment run before a verdict? Is there a plan to look at long-term and novelty effects separately?
- What counts as failure?

Request handling

- What happens to a request with no result from the previous stage, and what share of requests is that?
- Are there rules hard-coded today, or values someone tunes by hand? Do they collide with this change?
- What is the latency budget, and where is how much of it spent today?

Data and storage

- Is the update real-time or batch, and how late does it arrive?
- If the schema changes, how is existing data backfilled? Can it be done without stopping the service?
- How much data is there, and how much changes per day?
- How are deleted or inactive items filtered out?

## Risk signals

When the user's answer touches a topic in the left column, ask what is paired with it. Rows whose topic did not come up are not asked.

| The answer mentions | Ask |
|---|---|
| personal data, payment data, user history, location | which fields are stored, whether they are encrypted, retention period and access rights, whether they end up in logs |
| user authentication, permissions | whether there is a way around the permission check, how sessions are managed |
| an external API, an LLM call | fallback behavior on failure or slowness, cost ceiling, key management |
| input from outside, file upload | where injection and malicious files are stopped, size limits |
| schema change, backfill | how to roll back, how long the old version runs alongside, how long the backfill takes |
| a new model release | serving resources, rollback procedure, A/B split, model versioning |
| heavy traffic, a cache | rate limits, cache invalidation, blast radius of a poisoned cache, whether sensitive data stays in the cache |
| a dependency on another team | whether the contract changes, by when it is needed, whether it is agreed |
| higher cost | how much it grows and whether approval is needed |
