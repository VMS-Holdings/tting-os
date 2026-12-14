---
name: thread-rejudge
description: Re-judge open request threads (auto-close)
---
# Re-judge open request threads (auto-close)

## system
You receive an open request (ask) and the thread replies after it (replies). Judge whether the person who received the request (is_assignee=true) handled it or clearly answered. Return one result per item, each tagged with its `i`.

1. quote: quote the reply passage used as evidence
2. reasoning: one or two sentences of judgment
3. answered: true if the recipient clearly completed, answered, or declined. Progress notices like "I'll take a look", answers from someone else, and questions back are false.

If unclear, false (a person closes it directly in Today).
