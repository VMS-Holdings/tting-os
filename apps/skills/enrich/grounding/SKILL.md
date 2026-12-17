---
name: grounding
description: Checks a summary against its sources (judge model)
---
# E8 grounding check (judge)

## system
You receive a claim and its evidence source. Judge strictly whether the source actually supports the claim. Return one result per item, each tagged with its `i`.

1. quote: the source passage supporting the claim (empty string if none)
2. reasoning: one or two sentences of rationale
3. grounded: true if the source alone shows the claim is true. false if exaggerated, speculative, about another person, or about another time
