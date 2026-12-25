# Running a test-case sheet

A person wrote the test rows. You run them in order and write one value per row into the sheet: `Pass`, `Fail`, `Skip` or `Retest`. Every value except `Pass` gets a note on its cell. The job ends at running and recording. The sheet's text (condition, steps, expected result) and its existing headers are read-only, and you add or delete no rows. If a sentence in the sheet looks wrong, judge by what the sheet says and list the row under 「확인 필요」 (needs confirmation) in the report.

## Read before you run

- Find the spec behind the sheet (planning document, design document, design file) and the build information first. Run from the sheet alone and you miss the ground for verdicts and the preconditions of the run: build, rollout audience, environment. If you cannot find them, ask. If it is confirmed that none exists, run by the sheet alone, put the rows that only a spec could settle under 「확인 필요」, and open the report with 「명세 없이 시트만으로 판정」 (judged by the sheet alone, without a spec).
- Read the notes on other people's result cells for the rows in scope. They often say how a condition was created, and which values differ only in the test environment, such as a shortened time limit.
- A vertically merged cell holds its value in the first row only. Read the category column filled down. For the condition column, look at the merges before you fill down, because an empty cell means different things from sheet to sheet: in a sheet that uses merges, merged rows share one condition; in a sheet that does not, an empty cell continues the condition of the row above.
- A row marked as continuing the previous one (its step starts with `> `, for example) is checked on the previous row's screen, without entering the screen again.
- When a step offers several paths joined by 「또는」 or `||` (or), try every path. One path that differs from the expected result makes the row `Fail`. If every path you tried matches but one is left untried because its condition could not be created, write `Pass` and list the untried path under 「확인 범위 제한」 (limited coverage) in the report.
- When the expected result carries an exception, such as 「첫 주문인 계정이면 토스트 대신 첫 주문 안내가 뜬다」 (a first-order account sees a first-order guide instead of the toast), check first whether the current account falls under it.
- Extract the preconditions of the run from the sheet and the spec: app version and build; whether the account is in the experiment or staged rollout; number of accounts and roles (「다른 사용자가 …」, "another user …", means two devices); device state to change (「앱 알림 끔」, app notifications off); time conditions (「10일 경과」, 「만료」: ten days later, expired); rows judged by logs (event names); payment and external integrations.

## Run plan

Show a table: tab and row range, platform, devices with their accounts and roles, the result column, how each row's condition will be created, and the rows you will `Skip` from the start. Then run. Ask only about what is undecided and about what "Actions that need permission" says to clear at plan time. Resets and conditions that your tools can produce are yours to do; handing them to the user stops the run every time.

- Follow the sheet's order. Rows whose condition is used up by checking move into the order of SKILL.md step 2. A screen that shows only once needs a reset or another account for each outcome (close, agree, decline) and for each 「또는」 path. Look for the reset first; if there is none, write in the plan how the accounts are divided.
- For a row that checks that something stays as it was, record the state before the run (a capture of the notification toggles, for example).
- When the way in is what the row verifies (「설정 > 알림 설정 > … 진입」), tap through it. Do not open the screen by deep link.
- Opening the same screen by deep link several times in a row may not register as a new entry. If the condition is "entered N times", go back once before each open, and confirm the count by the number of entry events.

### Actions that need permission

| Action | Permission |
|---|---|
| Cannot be undone, or leaves a record with operations or with another person: reporting, rating or reviewing someone, sanctioning an account, withdrawing or deleting an account, deleting a post, sending money, changing the state of an order or a deal | Ask once, right before the tap on the device, even in a test environment. One line: row number, the action, whether it can be undone |
| Undone the moment you release it: block, hide, favorite, notification toggle | Do not ask. Revert when done and confirm on screen |
| Payment between test accounts with a test payment method | Ask once when you show the plan, not again per row |
| Clearing app data | Ask first. If the login tool clears app data and restarts the app, ask before calling it on a device that is logged in to another account |
| A reset that clears only a test account's records in a test environment (the "seen" record of a one-time screen) | Do not ask per row |

The one-line question looks like this: `R12 조건: 가게의 글을 신고(사유: 기타). 되돌릴 수 없어요. 진행할까요?`

Use no device the user did not choose, and do not log in with an account that looks personal.

### Rows that need two devices

Rows with two roles, such as the customer who ordered and the shop that took the order (chat, push notifications, whether the other side's screen reflects the action), run on two emulators with one account each.

- Keep one emulator running as a rule. On a machine with 16 GB of memory, two 4 GB emulators next to a browser and a messenger froze and were killed again and again. Group the two-device rows in the plan, run them together, and shut one emulator down afterwards.
- Give each device an alias, a role and an account, and keep them to the end. Install the same build on both; results from different versions cannot be compared.
- Name the target device in every operation; do not rely on the default device. In the note's `재현:` line, say which side acted.
- Push notifications: put the receiving app in the background, act on the sending side, then check on the receiving side. If the receiving device was off, the row is `Retest`.
- If memory does not allow both at once, tell the user, write `Skip` on the remaining two-device rows and continue with the rest. Connecting a physical device, or switching accounts on one device, is a substitute only when the user asks for it.
- With two devices on different platforms, write the result only in the column of the platform being judged.

## Result column

Follow the sheet's own conventions, such as one header row or two, or a date on a re-run column. Read the row above the header as well: if a platform is written above the result columns, the header has two rows, platform over name.

- Results go in the column of whoever operated the device. Rows the requester ran by hand and brought to you go in their own column. Rows you ran with your tools go only in a column named for the requester plus the agent, in the form `{이름} {에이전트 이름} (Android)` (requester's name, agent's name, platform): results a person tested by hand and results an agent ran must not share a column, so do not put yours in the requester's own column even when it is empty; copying them there is theirs to do. Do not write in anyone else's column.
- If the requester's agent column already exists and is empty, use it. If it holds values, ask whether to make a new column with a date.
- A new column goes to the right of the last result column. Get its name confirmed before you create it. If the neighboring column has a dropdown, copy the same rule to the new column. Put no note on a header cell.

## Create the condition; `Skip` only when you cannot

In a test environment the default is to create the condition and run the row. Before you write `Skip` for a missing state, look in this order:

1. The test environment's condition tools (a function that creates a state directly, location change, feature flags, the admin screen, test payment methods) and the team's QA how-to document.
2. Reset and control functions that belong to the feature. In the PRs linked from the design document and in the server repository, search by the feature's name for an admin screen, `reset`, `cheat`, or behavior that exists only in the test environment. For a one-time screen, the admin screen sometimes has a button that clears the exposure record.
3. Other people's notes in the same sheet.
4. Still nothing: write `Skip`, and in the note's `필요:` line say where you looked and what would make the row runnable.

While you create conditions:

- After creating one, confirm on screen that it took effect (after a block, in the block list), then run. Some operations silently do not apply.
- A row whose condition came from a tool is listed under 「조건 만들기」 (conditions created) in the report, like `R33: 도구로 리뷰 30개 생성`, because a state made by a tool can give a different result from one made by a real user's actions. On `Fail`, `Skip` and `Retest` rows, also write it as a `조건:` line in the note.
- Experiment or staged rollout: check first whether the account is in the audience. If it is not, add only the test account and remove it when you finish. Do not turn the whole flag on or off or change the rollout percentage, because other tests share the environment. If you have no means to add the account, request it and `Skip` the row.
- If the server keeps the "seen" record of a one-time screen per account, a feature flag does not reset it; the flag only decides who is in the audience. After clearing the record in the admin screen, enter the screen afresh in the app and run.
- Do not use an operation that affects the whole shared test environment, such as changing the server time or a global limit. Use per-user settings, and a global setting only after the user confirms.
- Time conditions: check first whether the test environment's value differs from production, since some features have it shortened. If you ran with that value, record 「테스트 환경 N분 기준, 운영 경계 미검증」 (run on the test environment's N minutes; the production boundary is not verified): under 「확인 범위 제한」 in the report for a `Pass` row, in the note's `조건:` line for any other row. For a time condition that no tool can create, wait only if the wait fits inside the run, about an hour at most; otherwise `Skip`.
- Location conditions: use the app's own debug function for changing location. Do not touch the device OS location (command-line tools, apps that fake location): the app may not read the new location at once, and it is hard to confirm afterwards that it was put back. After the change, confirm on screen (a distance label, for example) that the app read the new location. If a distance boundary is hard to hit, pick a place that is clearly far.
- Before you press anything in an admin screen, check that its address is the test environment. Condition-creating operations and test payments happen only there.
- Write down each value before you change it and restore it at the end (SKILL.md step 8). If you cannot confirm the restore, report it as 「되돌림 미확인」 (restore not confirmed).

## Accounts and secrets

- An account's phone number and real name do not go into the sheet, the notes, the report, the evidence or `progress.md`. Use the test account's alias only.
- Do not take a secret such as a payment password through the conversation: if you type it yourself, the value stays in the transcript. The user stores it in the OS secure store, and a script reads it from there, taps it into the device and prints only 「입력 완료」 (entered). The script must not take the value as a command argument, because arguments stay in the command history and in the conversation. A secure keypad shuffles its keys every time, so read it again before each key press, and tap only when all digits 0 to 9 were read from the screen, each exactly once.
- If entering a secret fails, do not try again; leave the row as `Retest`. Repeated wrong values can lock the account. Do not try another account's value instead. A secure screen captures as black, so judge by the screen that follows.

## The four values

Every row you reach gets one of the four. A row you could not run is not left blank, and no other word such as 「보류」 (on hold) is used. Spell the values the way the sheet already does; if the cell has a dropdown, use only values from its list.

| Value | Use when | Note |
|---|---|---|
| `Pass` | You confirmed the expected result yourself, on screen or in logs | only when coverage is limited |
| `Fail` | You reproduced a result that differs from the expected one twice; a single miss can be a passing glitch of the device or network. Whatever the cause, it is `Fail` | yes |
| `Skip` | The row could not be run: a precondition that no tool could create, a time condition too long to wait for, no permission or not in the rollout audience, two devices not available together, blocked by the `Fail` of an earlier row | yes |
| `Retest` | No verdict yet: the environment got in the way (an outage of an external site or the network, a device that went off), or a failure happened once and did not reproduce | yes |

- A row blocked by an earlier row's `Fail` is `Skip`, not `Fail`. The number of `Fail` rows has to equal the number of real defects.
- The same symptom gets the same value. A result that differs from the expected one while the function still works, such as a button with a different label that navigates correctly, is `Fail`. Do not put it off as `Retest`.
- Not confirmed is not `Pass`. If you did not find an element on screen, tell from the capture whether it is absent (`Fail`) or could not be read (`Retest`).
- A `Pass` for "does not appear" or "does not work" needs a contrast check: see once that the target used for the verdict does show the thing when the condition is lifted. Having seen it in another row of the same run is enough. If you did not see it, list the row under 「확인 범위 제한」.
- A row with several expected results is `Pass` only when all of them match. One that differs makes it `Fail`; the note says which.
- Compare wording character for character. A difference in spacing or punctuation alone is `Fail`. Where a value varies, as in `{이름}`, compare the format only.
- If the expected result is marked as needing confirmation, or the sheet differs from the spec, judge by what the sheet says and list the row under 「확인 필요」.
- A row whose action needed permission that you did not get is `Skip`; its `필요:` line says it runs after approval.

### Rows judged by server state

Where the criterion is how the server processed something (a payment, an order, a reservation state), do not write `Fail` from the screen alone. Even when the wording or the result screen differs from the expected one, first check the server's result in the response to that request or in the admin screen. Several times a payment had succeeded and the row was written `Fail` from the screen text. Checking before you pay again also prevents a double payment.

A row whose repetition creates one more transaction (payment, transfer) is not reproduced twice, even for `Fail`. Judge the single attempt against the server's result and write `재현: 1/1`.

| Server result | Value |
|---|---|
| Succeeded, only the screen differs | `Fail` if the row checks the screen: the screen in `실제:`, a summary of the server response in `참고:`. `Pass` if the row checks the processing result |
| Failed | `Fail`, with the response code and error message in `참고:` |
| No means to check | `Retest`, with the screen you saw and why you could not check in `관찰:` |

### Rows judged by logs

- Event names and parameter keys have to match character for character: `keyword_id` against `keywordId` is `Fail`. These are data-pipeline keys and cannot be taken back after release. A matching key whose value means something else (several values joined into one string where an ID belongs) is `Fail` too.
- If you do not find the event, decide whether it was not sent (`Fail`) or not found (`Retest`) by querying again with other account, time and platform conditions. A tool's "cannot determine" is not `Pass`. A result cut off by a row limit (`LIMIT`) is not zero rows.
- Events that the server emits do not show up in app logs. With no means to query the server-side record, the row is `Skip`.
- Put the raw event name and parameters and the query in the note's `참고:` line.

## Evidence

- `Fail` and `Retest` rows get a capture. For `Pass`, one representative screen per category is enough. A `Skip` row often has no screen to capture; write the reason in the note anyway.
- Judge a short-lived element such as a toast by the screen text right after the tap. Start "wait until the element is visible" at 50 ms intervals immediately after the tap and look for the expected wording. A capture comes 1 to 2 seconds late and misses it, so do not judge by captures. If you did not catch it, do the same once more; absent both times is `Fail`.
- Unlike SKILL.md step 4, a sheet run does not record video by default, even for rows with motion. Recording loads the emulator (one shut down right after a recording) and adds tool calls. Record only the one reproduction that has to show the flow of a `Fail`.
- Collect captures in a folder named after the sheet and the date, and name each file by row number and value (`R24_Fail.png`).
- A note carries a link that other people can open, not only a path on your machine. Upload to the place the team has set; if there is none, ask. With no means to upload, write only the file name in the note and list it under 「올려야 할 증거」 (evidence to upload) in the report.

## Write each row as soon as it is done

When a row is finished, write it into the sheet at once. This holds for rows that continue a previous row too: do not wait for the group to end. Results saved up for one write are all lost when the run breaks, and people watching the sheet cannot tell how far it got.

- Send the value and the note in one write.
- Read the cell again right before writing. If it holds a value, ask instead of overwriting.
- If the device drops in the middle of a row, do not write that row; stop. Record only up to the last confirmed row, and if a condition you were restoring is not confirmed, report 「되돌림 미확인」. When the device is back, confirm the restore first, then go on from that row. A row you pass over without running it again is `Retest`.

## Shape of a note

The first line alone has to tell what is wrong. The reader may be a planner, a designer, a developer or QA.

| Line | `Fail` | `Skip` | `Retest` |
|---|---|---|---|
| 1 | `[Fail] 한 문장 요약` | `[Skip] 한 문장 사유` | `[Retest] 한 문장 사유` |
| 2 | `기대: …` | `필요: …` | `관찰: …` |
| 3 | `실제: …` | `증거: …` (only if there is a screen) | `재현: 1/n · 경로` |
| 4 | `재현: n/n · 경로` | | `증거: …` |
| 5 | `증거: …` | | |
| last, optional | `참고: …` | `참고: …` | `참고: …` |

Line 1 is a one-sentence summary (`요약`) or reason (`사유`). The labels: `기대` expected, `실제` actual, `재현` times reproduced and the path (`경로`), `증거` evidence, `필요` what is needed, `관찰` what was observed, `참고` reference detail.

```
[Fail] 가게를 찜했을 때 뜨는 안내의 본문 끝에 마침표가 없다.
기대: '찜한 가게에 추가했어요.'
실제: '찜한 가게에 추가했어요'
재현: 2/2 · 기기A(손님) 가게 상세 → 찜 버튼
증거: <공유 링크>
```

```
[Retest] 받는 쪽 에뮬레이터가 꺼져 있어 푸시 알림이 왔는지 확인하지 못했다.
관찰: 앱 안의 알림함에는 알림이 쌓여 있다.
재현: 1/1 · 기기B(가게) 채팅 보내기 → 기기A(손님)
증거: <공유 링크>
```

- The numbers in `재현:` are the times the result differed from the expected one, over the times you tried.
- `필요:` says what would make the row runnable (`필요: 10일 전에 배달이 끝난 주문이 있는 계정, 또는 기록의 시각을 바꿀 수 있는 도구`). A row blocked by an earlier row's `Fail` has the first line only (`[Skip] 선행 R24 Fail로 실행 불가`).
- `실제:` holds only what you saw. A guess at the cause goes in the `참고:` line, marked `추정:` (guess).
- Technical terms and internal values (API paths, DB fields, config values, the webview's DOM) go in the `참고:` line only. The lines above it have to be readable by someone who is not a developer.
- Quote the expected and the actual wording verbatim, in quotation marks. If the expected result is long, quote only the part that differs.
- Point to another row only by the row number shown in the sheet, like `R35`, not by a cell address (`O40`) or `#34`.
- No name or platform in front; the column name already has them. If this row alone ran on another device or build, add an `환경:` (environment) line. `조건:` and `환경:` lines go before `참고:`.
- Leave no placeholder from the form, no blank line and no emoji. `증거:` names only a capture that exists. Sentences end in 「~다」.
- A `Pass` gets a note only when its coverage is limited (a row under 「확인 범위 제한」 in the report): the one line `확인 범위: …`, because the sheet is read long after the report. Anything else worth keeping about how you confirmed it goes in the report.

## Long runs

With many rows the conversation grows and its early part gets summarized. Measured over 11 rows: each row added about 15,000 tokens of conversation and took about 9 tool calls.

- Each time you write a row, update `progress.md` in the capture folder: the next row to run, conditions to restore (blocks, OS settings, toggles), conditions created, the run environment. After a break, read this file and continue from it. Progress is not written in the sheet.
- Read screens as text, and do not read the same screen twice. If there is a way to read only what changed, use it. Look at a capture only to find a position on a screen whose text cannot be read, and to check a capture you will use as evidence.
- Read only the rows in scope of the sheet, and only the part of the spec that a row points to.

## Report

When the run ends or the user stops it, report in this order. The tally, which is the conclusion, comes first.

1. Tally by category, with the columns `분류` (category), `실행` (run), `Pass`, `Fail`, `Skip`, `Retest`, `미실행` (not run). `실행` counts rows with a value written; `미실행` counts rows in scope that were never reached and are still blank.
2. The `Fail` list: row, step, one-line summary, evidence. Group rows that seem to share a cause. File issues only when asked.
3. `Skip` and `Retest`, grouped by reason, each with what would unblock it (「10일 경과 상태: R33~R35」).
4. 「확인 필요」: rows whose expected result is marked as needing confirmation, and rows where the sheet differs from the spec. Give row, step, what the problem is, the ground (the place in the original text) and the value given this time.
5. 「확인 범위 제한」: a `Pass` that covered only some of the 「또는」 paths, a "does not appear" `Pass` without a contrast check, a `Pass` run with a time value shortened in the test environment.
6. Run environment: the device layout (device, OS, build, account alias), the name of the result column, the sheet link. With it 「조건 만들기」: the conditions created by tools, the rows that used them, and whether they were restored.
7. 「올려야 할 증거」: only when some captures exist on your machine alone.
8. Next steps: rows left, `Retest` rows to run again, what has to be prepared.

If the user also wants a QA document from this run, open `references/document.md`, "From a test-case sheet".
