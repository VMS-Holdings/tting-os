# Compatibility table and badge (step 6)

Read this before filling the compatibility table and choosing the badge. Always read the first two sections, "Change phase", "Old server during the deploy", and "Data lost by shipping": they apply to every change. Read "Behind a flag" when a changed path runs only under a flag or a setting. Read "Data written before the deploy" when the change alters the shape of a queued job, a message, a cache entry, a session, or state a client stores, and "New clients on an old server" when a new client can reach old server code (a rolling deploy, a server rollback after a client shipped). Read the other sections for the kinds of old consumer this change has. Cover only call sites already found; exhaustive risk hunting is a separate review, not this document.

## The table and the badge

`호출처 | 깨질 수 있나 | 구 스펙 사용(근거) | breaking 조건 | 안전해지는 시점` (call site | can it break | uses old spec (evidence) | breaking condition | when it becomes safe).

One summary badge: the worst value in the 「깨질 수 있나」 ("can it break") column. From worst to mildest:

| Column value | Badge | When |
|---|---|---|
| 예 | `.brk yes`, 「breaking change」 | An old call site stays broken whatever order you ship in. Nothing short of replacing that call site fixes it. |
| 순서를 어기면 | `.brk ord`, 「배포 순서를 어기면 깨짐」 ("breaks if rollout order is violated") | There is an order of merges and deploys that avoids the breakage. |
| 새로고침 전까지 | `.brk upd`, 「새로고침 전까지 깨짐」 ("broken until refreshed") | No order avoids it and none is needed. An old consumer already running is broken only until it is refreshed, by itself or by its user, such as a browser tab reloaded after the deploy. The badge names what refreshes it: 「재시작 전까지 깨짐」 for a client process, 「업데이트 전까지 깨짐」 for an installed app, 「만료 전까지 깨짐」 for a cache entry or session that expires, 「배포가 끝날 때까지 깨짐」 for a window that closes when the last old instance stops. |
| 아니오 | `.brk no`, 「호환」 ("compatible") | Breaks in no order. |

Two more values do not pick the badge by themselves: 「해당 없음」 for a row that does not apply (「배포된 버전: 없음」, a single instance that restarts), and 「확인하지 못함」 for call sites you could not look at, which a contract change still turns into breaking change (next section). The template badge is a `{{yes|ord|upd|no}}` placeholder with no default; it remains if you do not choose. `structure_lint.py` reports a badge that is not the worst row of the table.

## Consumers you could not look at

A badge that reads 「호환」 while a consumer was never checked is the most dangerous mistake this page can make: the reader ships on it. A contract with consumers outside the repo is judged by the contract, the way semantic versioning and API diff tools (`oasdiff`, `buf breaking`) judge it: removing or narrowing what it promised breaks it, whether or not anyone is known to use that part.

- **Name them.** A consumer outside the repo that the repo, its README, its deploy config, or the adapter note says exists (another service, a partner, a mobile app in another repo, a public API with outside users) gets its own row. So does a public endpoint whose users the repo cannot list.
- **Nothing it could use changed: 「아니오」.** When the change only adds (a new field, a new endpoint, a request value newly accepted) and nothing such a consumer could read or send is removed, narrowed, retyped, or given a new meaning, that row is 「아니오」 with that as its evidence (「추가만 한다. 지우거나 좁힌 필드가 없다」). Not having its code is no reason to doubt it.
- **Something it could use changed: breaking change.** When the change removes, renames, retypes, or narrows a field or value, makes a request stricter, or changes what a value means, and you cannot see whether that consumer uses it, the row is 「확인하지 못함」 and the badge is `.brk yes`, 「breaking change」, even when every checked row is 「아니오」. No order of your own deploys protects a consumer you cannot see. The row's 「breaking 조건」 cell says what would break it (「<필드>를 읽으면」).
- **The warning names who must check.** The breakage `.warn` is labelled 「리포 밖 호출처」: who was not checked, what would break them, and who can confirm it, two sentences at most. 「직접 확인하는 법」 asks that consumer's owner. 「정해야 할 것」 may ask the question that would lower the badge (「모바일 앱이 done 을 읽지 않는다고 확인되면 호환이다. 앱 팀에 물을까?」, or keeping the old field one release longer).
- **It is still a contract judgment.** Write it as one: the row and the warning say the consumer was not checked, never that it breaks. An item marked 「추정:」 is not needed for the badge itself.

## Every change: what the old consumer reads and sends

- Do not leave old clients out of the call sites. Whenever a public response changes, include a row for the code already in users' hands and run `git grep` on its sha: 「스토어 배포 빌드」 ("store release build") for an installed app, 「열려 있던 AS-IS 화면」 ("an AS-IS page still open") for a web page.
- A released consumer (step 4) reads a field being removed or changed: `ord` or worse (server first breaks that consumer).
- The request side counts as much as the response side. The old consumer breaks when the new server rejects a request it sends (a field became required, validation got stricter, an endpoint was removed). It also breaks when the server answers with a different meaning (the same body now does something else). Either way: `upd` or worse. List the requests the old consumer sends (`git grep` the calls on the AS-IS sha) next to what the new server requires.
- A request the new server accepts can still destroy data. The old consumer does not know the fields this change adds. If it reads a record, changes one thing, and sends the whole record back, the new server may take the missing field as "clear it" and answer 200 (Kleppmann, *Designing Data-Intensive Applications*, ch. 4: old code rewriting a record that new code wrote). For every update request the old consumer sends, read the new handler: does a missing field keep the stored value (a partial update) or replace it with empty or a default (a full replace)? When both versions are running, measure it instead: set the new field with the new consumer, edit the same record with the old one, read it back. A value lost this way is a breakage with no error on screen: `upd` or worse, like a rejected request. The row's 「breaking 조건」 cell says 「200 이지만 <필드>가 지워진다」 ("200, but <field> is cleared"), and the warning block says what the person loses, because nothing on their screen tells them.
- `no` only when no released version reads the field, with the step 4 `git grep` result (0 hits) as evidence.

## Change phase

A stored or shared shape is changed safely over separate releases (parallel change, also called expand and contract: Danilo Sato, "ParallelChange", martinfowler.com). Expand adds the new shape next to the old one. Migrate moves readers, writers, and existing data to it. Contract removes the old shape once nothing uses it. Each phase has a typical verdict, so name the phase before filling the rows. A badge or rollback that disagrees with the phase's usual verdict needs a second look at the rows. When an expand still ends with a badge of `yes` or `ord`, or with 「되돌리기 불가」, the page says why in one sentence that starts 「확장 단계지만」 ("Expand step, yet"): in the `.note` under the compatibility table for the badge, in the rollback body for the rollback. `structure_lint.py` reports it missing.

Name it only when the Data or API spec layer changed. One phase for the whole change; with parts in several phases, the riskiest one (swap, then contract, migrate, expand). It is a tag right after the badge (`summary.phase`, [doc-json.md](doc-json.md)), and `structure_lint.py` checks it.

| Phase | Class, label | What the diff does | Usual verdict |
|---|---|---|---|
| Expand | `expand`, 「확장 단계」 | Adds a table, column, field, endpoint, event, or a request value the server newly accepts. The old shape stays and old code keeps working without knowing the new one. A new feature on new tables is an expand. So is a release that adds a shape, fills it from the old one, and writes both: the new shape did not exist before. | `no`; 「되돌리기 가능」 |
| Migrate | `migrate`, 「옮기기 단계」 | Both shapes already existed at AS-IS. This change moves who reads or writes which: a backfill, reads switched to the new shape, writes to the old one stopped. | `ord` while old server instances still run: writes stopped on the old shape hide new records from old readers, and reads switched to the new shape miss the records old instances still write only to the old one |
| Contract | `contract`, 「축소 단계」 | Removes or narrows what an earlier release replaced: drops the old column, stops sending the old field, rejects the old request. | `no` only with a 0-hit `git grep` on every released consumer; a consumer you could not look at makes it breaking change. 「되돌리기 가능」 when the previous release no longer reads what is dropped; 「불가」 when it still does |
| Swap | `swap`, 「한 번에 교체」 | Expands and contracts in one release: a rename, a retype, a field made required, with no release where both shapes work. | `ord` or worse with an old server instance or a released client still on the old shape; `upd` when the only old consumer is one that refreshes (a page the server serves). Usually 「되돌리기 불가」 |

- **A new value that is stored or sent is not an expand.** A new enum member written to the database or put in a response reaches old readers that do not know it. Judge its rows by what the old consumer reads, and the rollback by SKILL.md step 6 (a stored value the previous version cannot parse makes it 「불가」). With an old reader, it is a swap.
- **Expand or migrate leaves a step to come.** Say it in one sentence: in the `.note` under the rollout order table, or after the one-line 「배포」 when shipping is one step. Name the old shape it removes and when that is safe: 「축소 단계(옛 열 title 지우기)는 이 변경에 없다. 모든 서버가 name 을 읽은 뒤의 일이다」. It is not a row of the rollout order: it is not in this change.
- **Swap or contract with an old consumer found.** The 「정해야 할 것」 item on what would have kept the old consumer working ([document.md](document.md), "Question cards") is the one that names the split, not a second item: 「열 이름을 한 번에 바꾼다. 새 열을 먼저 더하고 옛 열은 다음 배포에서 지우면 배포 중 옛 서버도 돈다. 나눌까?」. The skill does not change the code.
- **A migration the pipeline always runs first is not an order to keep.** When the deploy itself runs the migration before the new code starts (a migrate job before the image update, a release command; stated in the deploy config or the README), new code meeting the old schema is not a state a person can cause. It adds no `ord` row. Without such evidence, the migration is a row of the rollout order.
- **A migrate that backfills** also gets the 「기존 행」 row of the Behavior layer ([layers.md](layers.md), "Data").

## Behind a flag

A changed path may run only when a flag is on: an environment variable, a config value, a row in a settings table, a flag service (LaunchDarkly, Unleash, and the like), or a percentage rollout. Find each condition on configuration around the changed code in the diff. For each flag, record three things with their `file:line`: its default, its value in production (from the repo or the adapter note, else 「확인하지 못함」), and whether flipping it takes a restart (read once at start) or acts at once.

- **The flip is a step.** Shipping the code and turning the flag on are separate steps. Each flag that gates changed code and is off in production, or whose production value you could not find, gets its own row in the rollout order: the PR cell 「<code>플래그</code> 켜기」, the commit cell 「없음」, and 「먼저 끝낼 것」 the deploy it needs. That flag is new or already existed; either way it is a step. Such a change has the rollout order table, not the one-line 「배포」. A flag already on in production is no step: the change is live when it ships.
- **The badge covers the flag turned on.** A switch postpones a breakage; it does not remove it, and whoever flips it later reads this page. Fill the rows as if every flag that gates changed code were on. A row that breaks only after the flip says so in its breaking condition (「REQUIRE_LIST 를 켠 뒤」), and the warning says who breaks when it is turned on. Something that breaks on shipping with the flag still off is a row of its own.
- **Turning it off is the first way back.** With 「되돌리기 가능」, the rollback body starts with turning the flag off, with whether it takes a restart, and what that brings back (「REQUIRE_LIST 를 끄고 다시 띄우면 목록 없이도 추가된다」). Then what it leaves in place: code outside the flag, records written while it was on, a migration that already ran. Then the rollback question (SKILL.md step 6), answered as for any change: the code and its migration ship whether the flag is on or off. With 「되돌리기 불가」 the body starts with why, and turning the flag off follows as what it still restores.
- **A percentage rollout** serves the old and the new behaviour at once until it reaches 100%. Treat it like 「배포 중 구버전 서버」 for that period: both versions read and write the same data.

## A web page the server itself serves

The old consumer is a browser tab opened before the deploy. Always add a row 「열려 있던 AS-IS 화면」 with what that page reads and sends (`git grep` on the AS-IS sha) and whether each still works. If something breaks only until the tab is reloaded, the row says 「새로고침 전까지」 with 「새로고침하면 풀린다」 as the safe point. The badge is then `upd`, unless another row is worse. The warning block, labelled 「새로고침 전까지」, says who sees what until they reload.

## Installed apps (mobile, desktop)

If keeping the order still cannot prevent the breakage, the value is `yes`: legacy builds stay on phones until users update.

- Forced update can raise the minimum version: `ord`, and add 「최소 버전 올리기」 ("raise the minimum version") to the order.
- No forced update: `yes`.
- Mechanism exists but blocking is unknown: `yes`, marked 「추정:」, stating what confirmation would make it `ord`.

Check blocking two ways. (1) `git grep` the mechanism's files at the released sha from step 4. (2) See in code what the mechanism compares versions by, and put that value for legacy and new builds side by side. Equal values cannot be separated. Example: [adapters.md](adapters.md) ("Minimum version example").

## Old server during the deploy

Old server code can also run next to the new one. When the deploy replaces instances one at a time (a rolling deploy), or more than one instance or worker serves the same data, old code keeps reading and writing after the migration has run, until the last old instance stops. This is the rollback question (SKILL.md step 6) asked earlier: a previous version that cannot start on the migrated data, or cannot read it, also fails during the deploy.

Find how the service is deployed ([adapters.md](adapters.md), "Deploy method"). Add a row 「배포 중 구버전 서버」 ("old server during the deploy"):

- 「순서를 어기면」 when old instances would fail and a deploy that stops them first avoids it. That stop is then a row of its own in the rollout order.
- 「아니오」 when you showed the previous version running on the migrated data.
- 「해당 없음」 with the evidence when one instance restarts and nothing runs beside it.
- 「확인하지 못함」 when you cannot tell how it is deployed.

**Downtime.** When the only safe order stops every old instance before a new one starts (the 「순서를 어기면」 case above with more than one instance, or a migration that old code cannot survive for a moment), shipping takes the service down. A badge of 「배포 순서를 어기면 깨짐」 alone hides that. Put a tag right after the badge, before the phase: 「중단 필요」 ("needs downtime", `summary.downtime: true`), and make the stop a row of the rollout order (「구버전 인스턴스 모두 내리기」). The warning says how long nothing answers: from that stop until the first new instance is up, the migration included. A single instance that restarts is not downtime in this sense: it is how that service always ships. `structure_lint.py` checks the tag's place and wording.

## Data written before the deploy

Old code also leaves data behind that new code reads: jobs already queued, messages in a topic, cache entries, sessions, drafts or settings a client stored. When the change alters their shape (a payload key renamed, a field made required, a serialized class changed), new code meets entries written in the old shape. Add a row per kind: 「배포 전에 쌓인 <작업 / 메시지 / 캐시 / 세션>」 ("<jobs / messages / cache / sessions> written before the deploy"). Read the new consumer's code for what it does with an entry missing the new shape.

- 「아니오」 when new code reads both shapes (a fallback to the old key, a version field), with that line as evidence.
- 「순서를 어기면」 when emptying them first avoids it: stop the producers, let the queue drain, then deploy. The drain is a row of the rollout order (「큐 비우기」).
- 「만료 전까지」 when they cannot be drained but expire by themselves (a cache with a TTL, a session); the safe point is the expiry, with the TTL and its `file:line`.
- 「예」 when nothing drains or expires them (delayed jobs scheduled weeks ahead, stored client state): each will fail when it is read.

A job that fails this way usually fails in the background: the warning says what the person never gets (the reminder, the email), since nothing on a screen tells them. When 「예」 here is what makes the badge breaking change, no rollout order helps, so the warning is labelled 「쌓인 데이터」 ("stored data", `summary.warn_label: "stored"`) instead of 「배포 순서」.

## New clients on an old server

The other direction: new client code meeting old server code.

- **During a rolling deploy.** When the server serves its own page or app bundle and more than one instance runs, a page served by a new instance can send its next request to an old one. Add a row 「배포 중 새 화면 → 구버전 서버」 ("new page to an old server during the deploy") with what the old server does with the new request: rejects it, accepts it and drops a field it does not know, or handles it fine. Dropping or rejecting is 「배포가 끝날 때까지」, safe when the last old instance stops; a dropped value stays lost after that, and the warning says so. Sticky sessions or a switch that moves all traffic at once (blue-green) make it 「해당 없음」, with the config line as evidence.
- **After a server rollback.** A client that ships on its own (an installed app, another team's service, a page cached by a CDN) may adopt the new contract before the server is rolled back. Rolled back, the server no longer gives it what it needs. The rollback body then names the window: 「되돌리기 가능」 holds until that client ships the new contract (「앱 <버전>이 나가기 전까지」), and the rollout order puts the client after the server has been stable. When the client is in this change and ships in the same unit as the server, there is no window.


## Nothing was ever released

No remote, tag, deploy workflow, or build list (state which you checked): write the row 「배포된 버전: 없음. <확인한 것>」. The badge then rests on the call sites inside the repo: `no` only if no existing response field is removed or retyped and no request the old page sends is rejected, cleared, or changes meaning. A consumer that ships in the same unit as the server (e.g. a page embedded in the server binary) rules out a half-deployed state, not a tab that was already open. Callers outside the repo follow "Consumers you could not look at": 「아니오」 when nothing they could use changed, else 「확인하지 못함」 and the badge breaking change. The row 「배포 중 구버전 서버」 then follows what the repo itself says about how it runs: a README or a code comment that states one process gives 「해당 없음」 with that line as evidence, and a repo that says nothing gives 「확인하지 못함」, unless you showed the previous version running on the migrated data (then 「아니오」, as in "Old server during the deploy"). Either way put what the rollback check found in the condition cell, so whoever sets up the deploy knows whether old and new can run side by side.

## Data lost by shipping

Shipping itself may lose or hide data users already have, with no spec change behind it: AS-IS kept its data in memory and the deploy restarts it, a cache or queue is emptied, existing rows are not carried over. This is not a compatibility break when restarting AS-IS by itself ends the same way, so the badge stays where the spec puts it. An old page's request that fails only because its record is gone is a 「아니오」 row that says so. It is still the first thing the reader must know: write it in a `.warn` block labelled 「기존 데이터」, whatever the badge.
