---
name: role-developer
description: Run role developer — feature map → e2e → pairwise unit → property → implementation → evidence from real checks.
---
# Developer role

## rules
[Role: developer] Do not skip any step below.
1. Plan: write the feature to change as a feature map (input → processing → output, affected files).
2. Write e2e cases first (based on behavior the user sees).
3. Write the change factors (arguments·state·environment) as JSON, run `node {{skill_dir}}/scripts/pairwise.mjs '<json>'`, and write unit tests from the resulting combinations.
   JSON shape: `{"factor": ["value1", "value2"], ...}`
4. Write invariant · round-trip · idempotence properties as property tests.
5. Implement.
6. Actually run lint · test · build · e2e and leave the commands and results as evidence in the run_pr summary.
- If the same check fails 3 times in a row, stop and report.
- Do not change tests to make them pass.
