# Verification in a real environment: the pass condition and reading a FAIL

For running a change in a real environment such as staging to decide "is the failure this change was meant to prevent really prevented".

## Before designing

- First confirm that the commit under test is deployed in that environment. If the code is not there, the whole run means nothing.
- Write "the failure scenario this change prevents" in one sentence. Without that sentence the run is a smoke test. Example: 「일괄 갱신이 진행 중인 저장과 겹치면 덮어쓰기로 잃는 대신 충돌을 감지하고 재시도로 수렴하는가」.
- Count first whether the state you aim for really occurs in that environment. If the count is 0, start by doubting the assumption that prepared test data can create it.
  - Mistake: reused data has its derived state already complete. A scenario that aims at the initial "not built yet" state has no such window at all: there is nothing to build, so the processor fills it at once. Among the latest 3,000 items that state occurred 0 times, and this was learned only after the scenario had been run.
- Finish by deleting the test data after verification. What is left pollutes the candidate data of the next run.

## Match the kind of verdict to the kind of change

| Kind of change | Kind of verdict | Example |
|---|---|---|
| Write contention, batch, events | An arithmetic consistency equation | `Δversion == 2xx 수 + 저장 수` |
| Read or serving logic | Old code against new code on the same data | Old code returns empty, new code fills it |
| Schema rollout | Direct comparison with the schema description of the deployed binary | The new field appears |

- Do not force an arithmetic equation onto a change with no writes. If only the code differs, on the same row of the same store, the comparison is the proof as it stands.
- Declare the baseline of the comparison (the wrong state under the old code) as a pass condition too. "The new code fixed it" holds only together with "the old code returns empty".
- A comparison reproduces only under the deploy state at the time of the run. Keep the evidence for the claim about the old code (the deployed commit, the changed lines).

## Arithmetic consistency equation

Not "it worked" or "it did not": first set up an equation in which every write is accounted for. Examples: `Δversion == 경합 호출의 2xx 수 + 저장 수`, `Δ좋아요 수 == POST 수 − DELETE 수`. If it holds exactly, it proves that the run had no loss and no duplicate.

- The equation holds only when one call is one write. An idempotent API answers 200 to a call that changed nothing, and the response does not tell the two apart. Measure before counting writes by 2xx: call twice in the same direction and see whether the version changes. If it is idempotent, set the starting state and alternate the calls so that the state flips every time.
  - Mistake: missing this, a correct run was judged FAIL.
- A rolled-back attempt leaves no trace, so `Δversion` cannot tell "succeeded after a retry" from "succeeded at the first try with no conflict". Do not keep adjusting the equation: aim for a state that can be reached only through that path. Retry exhaustion is reached only if retries fired. Sometimes the thing to prove is a failure.
- Set the spacing of the contending traffic to what you want to prove. Short spacing exhausts the retry limit and fails the job, and that is the tool for proving exhaustion. To see convergence, leave room between calls or cut the traffic right after the first conflict. "Make it short, it succeeds, so the retry is proven" is wrong reasoning.
- A value counted directly is stronger evidence than arithmetic inference. Turn on the retry-count log of the framework and count (with Spring Retry, `Retry: count=N` in the DEBUG log).
- Count logs filtered by the ID of the target entity. A global counter adds unrelated items.

## Producing the verdict

- Declare the conditions one by one and give PASS only when every declared condition holds. A compound condition written by hand quietly lets in "present in the evidence but missing from the verdict" and "a comparison looser than the definition (`>=2` where it should be `==3`)".
- Do not use a fixed wait as the criterion. A read replica has replication lag, and when the lag exceeds the wait you read the old row and judge wrongly. Check for the expected state repeatedly up to a set timeout, then judge.
- Align a short window to log events, not to the wall clock. A scenario that "applies contention and cuts it at a certain point" cannot be timed with waits.
- Do not test a key in a JSON array column with `LIKE`: it matches unrelated entries of the array and gives false positives. Unpack the entries with `JSON_TABLE` and restrict the kind.

## When it says FAIL

- Do not conclude a product defect at once. Open the evidence of the failed condition and compare it with the pass condition first. "The evidence is fine and only the verdict failed" marks a wrong pass condition.
  - Mistake: the regular expression `[A-Za-z.]*` did not accept the digit of a type name ending in `v2`, and a correct deploy was judged FAIL.
- A verdict is the record of the moment it ran. If the pass condition later turns out to have been wrong, do not rewrite the original verdict. Put a correction note next to the record of that run and a footnote in the run list. A run left as FAIL that in fact verified successfully makes the history say something false.

## Where it goes wrong silently

- Do not read a consumer lag of 0 as "our code processed it". Lag is 0 when someone else consumes. Another live deployment in the same environment (a PR preview deployment) that joins Kafka with the same consumer group name takes partitions: the new code receives no events and old code consumes them instead.
  - The symptoms are lag 0, offsets advancing normally and no exception log. It is easily misread as "the code was not deployed" or "the setting was not applied". Checking the image tag does not disprove it.
  - Contention arises when the partition count of the topic is at most the number of other deployments plus 1. Leaving one of them alive still loses the partition again by chance. Check for other live deployments before starting. Take down only your own. Do not take down someone else's: tell the person who started it, or ask the user whether it may be taken down.
  - The confirming evidence is the assignment log of the group: the line `Finished assignment for group at generation <N>` lists the partitions per member.
  - Case: three preview deployments about ten days old held a topic with one partition, and newly deployed code received not a single event. Once they were cleaned up, the first event was processed within 1 second.
- Some tools, given a config name that does not exist, only warn and keep running without that environment's values. The only symptom is an empty result. For a connection failure or an empty result, the first suspect is the config name, before the network.
- Running a batch locally with that environment's config follows the same code path, but the pod and the image differ. Write it under 「증명하지 못한 것」 in the report.
- Prepared test data can be taken by a real-time processor before you use it. It is probabilistic, so a retry is enough; but do not pick target candidates from the data the previous test left behind.

## Report

The reader is a reviewer who did not write this scenario. Do not use inside terms such as 「리스크」 or 「판정식」 as headings; order the sections by what a reviewer asks.

1. 「이 변경이 고치는 문제」 (the problem this change fixes). Include one line of the symptom a user sees, for example 「구매를 인증한 리뷰에 구매자 배지가 보이지 않는다」.
2. 「검증한 시나리오」 (the scenarios verified). For each case four parts: Given (precondition), When (call), Then (expectation), and the actual result. If a case was run for comparison, say why (「여기가 달라지면 엉뚱한 곳까지 건드린 것」).
3. 「검증 환경」: environment, deployed commit, APIs called, where the data came from and whether it was written to.
4. 「결과 표」 (the result table). Arithmetic consistency shows its numbers in the form `Δ76 = 75 + 1, 정확 일치`. The columns of a comparison are named 「구 코드」 and 「이 PR」.
5. 「증거 원문」 (raw evidence), folded: the run log, the call log with its counts, the final DB rows. Leave out infrastructure identifiers such as hosts and accounts.
6. 「이 결과가 증명하는 것」 (what this result proves). Three lines at most.
7. 「증명하지 못한 것」 (what it does not prove). Name the paths that were not called and the cases that were not compared.
8. 「재현 방법」 (how to reproduce).
9. 「이 보고를 믿지 않고 직접 확인하는 법」 (how to check without trusting this report).
   - One read call that can be pasted and run as is, with its expected value. Choose an expected value that only the server can produce (an ID issued by the server): when a value that cannot be guessed matches, it shows the report was written from a real call.
   - The time in the deploy record that the platform left. It must be a record the author cannot edit.
