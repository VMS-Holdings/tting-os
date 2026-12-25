# Rolling restart of a stateful cluster

For a roll that takes nodes down and up one at a time: may it start, should it stop, is it finished. The rules come from Elasticsearch clusters run by the ECK operator on Kubernetes. For another store, drop the setting names and keep the way of judging.

## Where the numbers come from

- Copy numbers and targets only from the output of commands and scripts. No guessed values.
- The expected duration before the roll comes from a plan calculation, not from a guess or from another cluster's measurements. The remaining time is the planned value until 2 nodes have cycled, and after that the measured interval times the nodes left.
- Measure progress and intervals from pod creation times. The first line of a watch log is when the watch started, not when the roll started.
- A "restarted node" is one whose process uptime began after the roll started. This also works for a roll that does not change the version.
- Get a peak with `max_over_time` over the whole roll window. An instant query misses the peak.

## Does this change cause a roll

- In ECK, a roll is caused by a change in the pod spec of the Elasticsearch resource. Look at four places: `spec.image`, `nodeSets[].config`, `nodeSets[].podTemplate`, `nodeSets[].count`. Lowering the count brings shard moves; raising it brings no roll.
- A script mounted as a directory takes effect from the next start, without a roll. "I edited the script, so it will roll" is a wrong expectation.
- Decide mechanically, from the diff of the rendered output. If the target is not found, the tool must fail: rendering in the wrong repository quietly yields "no change", and that cannot be told from "no roll".
- If the branch is behind the default branch, check for reverts first: this merge can revert an earlier change that was merged in between. It does not show in the file diff; it shows only when the rendered output is compared per `(kind, name)`. A "deletion" there is a revert.
- If `maxUnavailable` is not 1, several nodes go down at once and the one-at-a-time premise breaks.
- If the operator's version moves, plan as if every cluster it manages may roll together.

## Signals during a roll

| Signal | Reading |
|---|---|
| The cluster is yellow | Normal during a roll: some copies are missing for a while |
| The number of unassigned shards | The number is not a signal. In a roll that does not move shards they pile up in delayed waiting, which is normal. Decide only by whether any has the reason `ALLOCATION_FAILED` |
| p99 spikes once | Expected when a cold node rejoins. It does not change the verdict |
| p99 over the roll SLO for 2 or more consecutive 1-minute buckets | Needs a look. An empty bucket breaks the run |
| p99.9 | Not used for the verdict. Record it as an observation |
| Restart count | Count only pods created after the roll started |
| A created pod does not become Ready | Looked at apart from the restart count. See "Stalls" |
| The log of a restarted node has a line about opening with an empty synonym dictionary, old GC, or heap at 85% | A signal to ask whether to stop. An index opened with empty synonyms, because they could not be read, changes search results at once. The log wording differs per version, so search for `synonym` (for example `Using an empty synonyms map`) |
| The status line is blank | Suspect the query address before the roll |

- Do not judge unassigned shards against the delayed counter (`delayed_unassigned_shards`). When restarts are registered through the Node Shutdown API, that counter going down to 0 is normal.
  - Mistake: judging by this counter raised one false alarm.
- Consecutive overruns come from `python3 scripts/verdict.py streak --line <roll SLO> --need 2 <1-minute bucket values>`, with `-` for an empty bucket. If no roll SLO is defined, use 5x the p99 of the hour before the roll.
- Counting restarts over all pods is wrong.
  - Mistake: one restart left on a pod created two months earlier kept the alarm on for the whole roll. In that state a real crash is masked.
- A failed query must not print as 0. If the response is not 2xx, discard the body and return a failure. A failed log read also becomes a count of 0, so report the failure separately and read again from the start of the roll. After 3 consecutive failed queries, notify, and leave that span as 「정상인지 확인하지 못함」.
- Run a watch that counts consecutive occurrences detached from the session. Each time the watch tool expires, the run count and the signals already notified are reset, and there is a gap until it is set up again.

### Stalls

A container that never started has a restart count of 0. A watch that looks only at restart counts does not catch a roll that has stopped.

- Case: a pod that could not create its container because of a config error held the roll for 90 minutes with a restart count of 0.
- Look at the waiting reasons of the containers and initContainers of pods created after the roll started (`CreateContainerConfigError`, `ImagePullBackOff`, `CrashLoopBackOff`).
- Even with no reason shown, a pod that is not Ready within the set time limit after creation is stalled. Set the limit generously above the normal cycle (10 minutes when the normal cycle is 7 to 8).
- If the container started and every init finished but Ready is late, a postStart hook may be running. That is normal.
- A stopped roll has a deadline. If the node does not return within its return budget (the allocation delay given for the restart), copies start to be reallocated to the remaining nodes, and are moved again after the node returns.

### Is it finished

- Do not judge by "every pod restarted" or by comparing revisions. Under the OnDelete update strategy the StatefulSet's `currentRevision` is not updated, so every finished cluster looks "in progress".
- It is finished when `updatedReplicas` and `readyReplicas` equal `replicas` and there are pods created after the roll started. `readyReplicas` is included because the last node is recreated a few minutes before its warm-up ends.

## When p99 exceeds the roll SLO

Tell the cause by when it exceeds. The remedies point in opposite directions.

| When it clusters | Reading | Direction of the remedy |
|---|---|---|
| Right after a node comes back Ready | A cold node rejoining | Lengthening the time over which a new node takes traffic gradually helps |
| While a node is down, or throughout the roll | CPU saturation on the remaining nodes | Lengthening that time makes it worse. Consider adding replicas after the roll |
| On one index only | The warm copies of that index cannot carry the load | It happens even with 2 replicas |

- Exceeding for the first time with no infrastructure change means the index or the search volume grew and the cache has become too small.
- If a spike coincides with "node k just returned and node k−1 went down", check whether two copies of the same shard were cold together. Record such pairs before the roll.

## Unintended restarts

- Decide by the reason on the unassigned shards. Within delayed waiting, leave it. `ALLOCATION_FAILED` that remains for more than 3 minutes means the retries are used up, and it does not heal by itself. `POST _cluster/reroute?retry_failed=true` makes it retry. If that request was not under 「승인하면」 in the start briefing, get approval before sending it.
- If it repeats, split by axis. Only the container restart count rose: a container crash. A pod was newly created: the worker node went away.

## Was it applied

- An AWS EBS volume modification counts only when `describe-volumes-modifications` shows `ModificationState=completed` together with the target value. `describe-volumes` shows the target value before the modification ends, and counting completed alone mixes in past modifications.
- A value set outside the source of truth (the declaration the operator reconciles to) is reverted at the next sync. Check that the value is still there after a sync period has passed.

## Undo before finishing

Temporary settings applied during a roll stay on without any symptom unless they are undone.

- Case: the restore step of a hook failed silently, and the setting that turned rebalancing off was still there after the roll ended. The roll itself ran to the end.

| If you applied | Undo | If left |
|---|---|---|
| Snapshot scheduler stop (`POST _slm/stop`) | `POST _slm/start`, then confirm `operation_mode: RUNNING` | Snapshots keep not running |
| Rebalancing off (`cluster.routing.rebalance.enable: none`) | `null` on the same key | Rebalancing stays off |
| Concurrent recoveries or concurrent rebalances set at runtime | `null` on the side where it was set (persistent or transient) | It overrides the declared setting, so you cannot verify that the declared value takes effect |
| A node shutdown registered by hand | `DELETE _nodes/<id>/shutdown` | That node stays out of allocation |
| Operator management off (`eck.k8s.elastic.co/managed: "false"`) | Remove that annotation | The operator does not manage the cluster |
| An alert silence | Delete the silence | A real stall is not heard |
| A forcing setting that skips a safeguard | `null` on the same key | At the next roll the safeguard is gone with no symptom |

- Only the keys a roll sets count as leftovers. Other persistent settings are operating values. A value equal to the declared setting is intended and is not undone.
  - Mistake: a persistent setting kept as an operating value was read as a leftover and reported as "remove it".
- Check for leftovers after the Ready count equals replicas, and look again a few minutes later. At the moment the cluster turns green the hook of the last node has not finished, and a check at that moment gives a false positive.
- Runs that fall while the snapshot scheduler is stopped are skipped, not postponed. `next_execution` still shows and looks like a postponement, but nothing runs. When the roll ends, list the skipped runs in the end report and ask whether to run one by hand.

## Start briefing and end report

Show the briefing and get approval before actually sending anything. A developer who is new to that system must be able to tell from it alone "what is being done now, why, and for how long" and "is the state fine".

- The order and titles of the fields are fixed. A field that does not apply is kept and filled with `없음` or `해당 없음`: the reader decides from these fields alone whether the state is fine, and a missing field reads as not checked.
- Spell a term out once in parentheses at its first use, for example `green(모든 shard 가 노드에 배치됨)`, `replica 0(복사본이 없어 노드가 내려가면 그 데이터가 보이지 않음)`.
- If there is a reason not to start, put it at the top and propose an action instead of asking for approval. Such reasons: the cluster is not green, an index has replica 0, the roll overlaps a full reindex or a snapshot.

Start briefing fields:

```
무엇을 하나: 무엇을 왜 재시작하는지 한 문장. 서비스 영향
현재 상태: 실행 환경, 클러스터 상태와 노드 수, replica 0 이거나 green 이 아닌 인덱스, 겹치는 작업, 롤 유발 판정, 그 밖에 눈에 띄는 것
어떻게 하나: 방식과 그 방식을 고른 이유, 대상, 순서
얼마나 걸리나: 노드당 시간 x 대수, 끝나는 예상 시각, 노드당 시간의 근거
승인하면: 보낼 명령과 그 뒤에 할 일
```

The first line of the end report is the verdict.

| Verdict | Condition |
|---|---|
| `중단` (stopped) | The roll was halted. Or a node that was not restarted remains. Or the cluster did not return to green |
| `완료했지만 확인 필요` (finished, needs a look) | Every node was restarted and the cluster is green, but at least one of the reasons below occurred |
| `정상 완료` (finished normally) | Neither of the two above |

Reasons for `완료했지만 확인 필요`:

- The watch notified at least once. This covers a restart of a pod created after the roll started, `ALLOCATION_FAILED`, a stall and a stop signal.
- The roll SLO was exceeded for 2 or more consecutive 1-minute buckets. Or 5xx rose above the hour before the roll.
- A node did not return within its return budget and shards were reallocated.
- A temporary setting applied during the roll was left on for a reason.
- There was a span of 3 consecutive failed queries, so whether things were normal during it was not confirmed.

Keep this verdict even when the matter was already handled: the cause still needs a separate look. Yellow during the roll, a single spike of p99 or p99.9, unassigned shards piled up in delayed waiting, and a gap between the expected and the measured duration are not reasons. If the verdict is not `정상 완료`, give the reason in one line right under it.

End report fields:

```
무엇을 했나: 방식과 대상, 시작과 종료 시각, 실제 소요(예상 소요), 노드당 실측(예상)
서비스 영향: p99 와 p99.9 의 peak(롤 직전 1시간 값), 롤 SLO 연속 초과, 5xx, 감시가 알린 것과 처리
마무리 상태: 클러스터 상태, 새로 기동된 노드 수, unassigned, ALLOCATION_FAILED, 임시 설정 항목별 「되돌림」 또는 「남김(이유)」
남은 일: 담당과 시점
```

Write expected values next to the measured ones. If the watch notified, state what it was and how it was handled, leaving nothing out.
