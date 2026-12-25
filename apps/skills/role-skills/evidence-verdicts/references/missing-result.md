# An item that should be in the results is not

For pipelines that pass through indexing, candidate generation, filters and ranking in turn, such as search or recommendation, when the question is 「이 항목이 왜 안 나오나」 or 「이 검색어에 이게 왜 뜨나」. The output is a verdict, its evidence and the next owner. Changing configuration and judging whether the ranking quality is good are not done here. Do not state a verdict without its evidence.

## Pick the entry point from the symptom

A wrong entry point makes every later stage run for nothing.

| Symptom | Look first at | Common verdict |
|---|---|---|
| 「아예 안 나온다」 | Reproduce, index, candidates, in that order | `색인`, `쿼리` |
| 「나오긴 하는데 너무 아래다」 | Reproduce, then straight to ranking | `랭킹` |
| 「특정 사용자만 안 나온다」 | Reproduce with the reporter's user ID. If experiment assignment is a hash of the user, your own ID shows another group | `요청`, or a difference in experiment group |
| 「웹에서만, 앱에서만」 | Which configuration that screen uses. Pipeline composition can differ per screen | You were diagnosing another configuration |
| 「필터를 누르니 이상하다」 | If the filter turns the search term into a different query, reproduce with the converted query, not the reported term | `요청`, `쿼리` |
| 「지도에 안 보인다」 | Whether it is in the result list. If it is, the matter is the display range | |

## Before starting

Stage composition differs per request type. Extract the actual stage list of the target request type from the current configuration, and assume only the stages that appear there.

- Do not state the names of stages, filters or candidate generators from memory. Configuration changes often.
- When a document or a migration plan differs from the actual configuration, the result of running the configuration is right.
- The same request type can exist in both an old and a new configuration. Decide which one the request entered before looking; otherwise you diagnose another pipeline.

## Stages are passed in order

Each stage is a gate that qualifies you for the next one. Skipping one gives a wrong answer.

### Reproduce

Reproduce in the same experiment group as the reporter. If the pipeline itself differs by group, every later observation made while looking at another group is void.

「재현되지 않는다」 is not a verdict. Before going to `요청`, rule out three things:

1. Experiment group. Did you retry in the same group, with the reporter's ID?
2. Time. An index gap or delay present at report time may have cleared since. Compare the document's index time with the report time. If it was a delay that has cleared, the verdict is `색인`, noted as 「지연」, and the recurrence condition goes to the data owner. Do not close with 「재현 안 됨, 종료」.
3. Location and parameters. Did you match the search location (coordinates) and the other parameters to the reporter's conditions?

Still not reproduced after all three: `요청`. The evidence is the difference between the reporter's request and yours.

### Index

Look the document up in the store directly by its ID and confirm two things: the document exists, and the actual value of the field in question equals the expected value.

- No document, or a different field value: `색인`. Hand over 「없음」 and 「지연」 as different things: events that do not flow in real time and need a backfill call for a different action than late arrival.
- The name of a request option and the name of the stored field can differ: an "in stock" option that is really a range condition on a stock-quantity field. Looking up by the option name misreads it as "not indexed". Find the real condition in the code that builds the query and look up that field.
- Finding `색인` is not the end. Reproduce the same search term with another document whose index is fine, and if that one is missing too, go on to the next stage.
  - Case: an index gap on some documents and a bug in query building existed together. Stopping at the first cause misses the engine-side problem that came with it and lengthens the diagnosis by a day or more.
- If the index is fine, run the query the engine actually sent against the store as is. If the store returns the document and the engine's result lacks it, that alone is strong evidence of `버그`.

### Candidates

The target document is in the final result, or in the list of filtered-out items, or in neither. In neither means it never entered candidate generation: no amount of looking at filters and scores answers that, and you need the query that was actually sent. With several candidate generators, first decide which one should produce this document and look only at its query.

What to check in the query actually sent:

- Is the search term in the query the same as the one typed? If not, the engine changed it (typo correction, removal of certain words). A correction may not show on the query-analysis screen and is caught only by comparing with the raw input. If an odd correction is the cause, the verdict is `쿼리`, with the term before and after correction as evidence.
- For each filter condition ask "why is this here": sent by the request, inferred by query analysis, or always added by code. For an inferred one, check how query analysis classified this term; a wrong classification has narrowed the filter in real cases.
- Always suspect an empty search term with filter conditions still attached.
  - Case: words agreed to be sent as filter options are stripped from the term before matching. Searching one such word alone makes the term an empty string, which is normal so far. But a strict category filter inferred from the term stayed attached to the empty term, and the candidates became 0.
- If a required value is missing, an empty list goes into the `terms` clause as is and matches nothing. It is a normal response with 0 results and no error, so logs do not catch it. Check whether the array of `terms` is empty. If the caller did not send the value, it is `요청`.
- A document under the score threshold of vector candidates (`min_score`) drops out without a log.
- Location range conditions, and the text simply not matching (with Elasticsearch, check with `_explain`).
- It may have been cut by the cap on the number of candidates. That is closer to `랭킹`.

Caused by a filter or parameter the request sent: `요청`. Caused by the query-building logic or the configuration: `쿼리`. An option the caller did not send, so that a default applied, is also `요청`.

### Filters

- An empty filtered-out list does not mean the document passed the filters. If that request type has no filter stage, the list is always empty; the exclusion then happens in the conditions of the store query. Check against the stage list extracted at the start.
- If it was filtered out, find the definition in the configuration by the name of the filter that dropped it, and look at the actual values of the variables in its formula. Only the formula and the values together show why it was dropped.
- If a side value that a filter or score refers to is empty, the result goes wrong with a sound formula. Many rules are designed as "pass when the value is absent", so the gap goes by silently. Re-send the same request two or three times to tell the branches apart.
  - Always empty: the configuration has no step that attaches the value, or the target document has no source data. After checking the configuration it is `쿼리` or `색인`.
  - Empty only sometimes: when the upstream call that fetches the value fails transiently, only that batch drops out silently and the request is not interrupted. The configuration shows no cause however long you look. Check the upstream error rate and hand it over as `버그` with the reproduction time.
- Rules with the same name can exist in two stages with different effects: one removes from the results, the other removes only from the calculation of the map's display range. The cause of non-exposure is the one that removes from the results. Naming the display-range stage as the cause is almost always wrong.

A rule kept as policy: `정책`. Dropped against the rule's intent: a `버그` candidate.

### Ranking

In the candidates, past the filters, only ranked low: `랭킹`. Point out which score component is low and hand over. A model score comes out low when its input values are empty, so check again that the side values were filled.

## Verdicts

| Verdict | Condition | Evidence to leave | Next owner |
|---|---|---|---|
| `색인` (index) | The store has no document, or the field value differs from the expected one | The direct lookup result, and whether it is 「없음」 or 「지연」 | Data owner |
| `요청` (request) | Not reproduced after the three exclusions. Or a filter or parameter the request sent is the cause | The difference between the reporter's request and the reproduction request | Owner of the calling side |
| `쿼리` (query) | Indexed but not among the candidates | The query actually sent, the causing condition, the path of the file that builds that condition | Engine owner |
| `정책` (policy) | A policy rule removed it as intended | The rule name and where it is defined | Policy discussion |
| `랭킹` (ranking) | Exposed but ranked low | Values per score component | Experiment and tuning |
| `버그` (bug) | Indexed, returned by a direct store query, but dropped against the intent of a rule | All evidence of the earlier stages and a minimal reproduction command | Engine owner |

- Only `색인` and `요청`, whose evidence is objective, may be closed without going through the engine owner.
- `정책` and `랭킹` are not the end. Even when it looks intended, leave the evidence and tell the engine owner. Covering a real bug as intended behaviour is the worst failure of this diagnosis.

## What a handover carries

When handing over as `쿼리` or `버그`, with all of the following the receiver does not have to start again from reproduction:

1. The reproduction command and the search term typed
2. The direct store lookup result (the document exists, the value of the field in question)
3. The stage that blocked it and that stage's output
4. The experiment keys and groups applied
5. Expected and actual behaviour
