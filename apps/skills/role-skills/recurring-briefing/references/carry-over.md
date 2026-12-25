# Carry-over between rounds (`회차 이어받기`)

How a report issued every round takes over the key figures, issues and follow-ups of the round before. The values to carry are planted in the output itself, and the next round reads them from that output. There is no separate store for them. Examples use the order-operations check of an online bookstore.

A round goes: read the previous output (`carry_state.py --day`), query this round's numbers, attach a trend to every issue, decide the status of every open follow-up again, write in the output shape, plant the values in the output or in a carry file, check (`carry_state.py --check`), send, and leave the address it was sent to in the round folder, where a rerun looks for it.

## What is carried and what is rewritten

| Part | Read from the previous round | Do this round |
|---|---|---|
| Key figures (`핵심 수치`) | Name and value | Write the change beside this round's value. If the previous value is empty, write no change |
| Issues (`이슈`) | Label, first-seen day, count | Attach the trend ("Issue labels and trends") |
| Follow-ups (`후속 작업`) | Number and fields of the open ones, last round's 「왜」 (why), numbers of the closed ones | Move every open one over and decide its status again ("Follow-ups") |
| Deferred (`미룬 것`) | Candidates that were not carried, with the reason | Put them up first as this round's candidates |
| Notes (`덧붙임`: cautions, sources) | Not read | Written anew for this round |

- Read only the planted values from the previous output; `scripts/carry_state.py` does the reading. The visible sentences may be worded differently every round.
- The change from the previous round is shown only, like the change from the previous day, and is not a verdict. A figure that needs a verdict gets it the way a monitoring item does, from `scripts/band_check.py`.
- Example values that came filled into a template are not a previous round. Carry over only what was read from the previous output.
- A result that can be stated only by comparing numbers before and after, such as the effect of a change, is not carried while the deploy is less than 2 weeks old or the experiment is still running. Put it under 「미룬 것」 with the reason. An issue's `해소` and a follow-up's `완료` are not such results: carry them in the round that confirmed them.

## Where the values are planted

Rounds are told apart by decision day.

A report issued as HTML plants the values as `data-` attributes on the elements that show them.

| What | Attribute | Value |
|---|---|---|
| Decision day | `data-round` | One per document |
| Key figure | `data-kpi`, `data-value` | Name and number. For a metric on the item list, use that name as it is. A figure that could not be refreshed gets `data-value=""` |
| Issue | `data-issue-key`, `data-since`, `data-count` | Label, first-seen day, this round's count |
| Follow-up | `data-fu`, `data-state`, `data-kind`, `data-pri`, `data-owner`, `data-since`, `data-ticket` | Number, status, kind, priority, owner, registration day, ticket |
| Title, why, done-condition | `data-field="title"`, `data-field="why"`, `data-field="done"` on an element inside the issue or follow-up element | The text of that element |
| Deferred | `data-deferred` | The text of that element |

```html
<main data-round="2026-11-08">
  <div data-kpi="pay_success_rate" data-value="96.4">96.4% (3,972/4,120)</div>
  <div data-kpi="cs_tickets" data-value="">조회 실패 (상담 도구 권한 만료)</div>
  <article data-issue-key="checkout-coupon-reject" data-since="2026-11-05" data-count="42">
    <h3 data-field="title">쿠폰을 적용한 주문이 결제 단계에서 거절된다</h3>
  </article>
  <table>
    <tr data-fu="FU-07" data-state="진행" data-kind="변경형" data-pri="P1" data-owner="결제" data-since="2026-11-05" data-ticket="">
      <td data-field="title">최소 주문 금액 검사에 배송비를 넣는다</td>
      <td data-field="why">쿠폰 거절 42건이 모두 배송비를 빼면 기준에 못 미치는 주문이다</td>
      <td data-field="done">배송비를 넣어 기준을 넘는 주문에 쿠폰이 적용된다</td>
    </tr>
  </table>
  <ul><li data-deferred>검색 정렬 변경의 구매 전환 효과: 배포 6일째라 결과를 말하기 이르다</li></ul>
</main>
```

- Do not rename or remove the attribute names, the sections of the template, or their order. The page looks the same while the next round's carry-over silently breaks.
- Issue every round as a new document and add it to the place where round outputs pile up. The next round reads the last document there as the previous round. If the user points at another document, use that one.

A post that cannot hold attributes, such as a chat message, leaves the sent text and a carry file (`이어받기 파일`) together in its round folder. The file holds the same things as the attributes.

```json
{"round": "2026-11-08",
 "kpi": [{"key": "pay_success_rate", "value": 96.4, "text": "96.4% (3,972/4,120)"},
         {"key": "cs_tickets", "value": null, "text": "조회 실패 (상담 도구 권한 만료)"}],
 "issues": [{"key": "checkout-coupon-reject", "since": "2026-11-05", "count": 42,
             "title": "쿠폰을 적용한 주문이 결제 단계에서 거절된다"}],
 "followups": [{"id": "FU-07", "state": "진행", "kind": "변경형", "pri": "P1", "owner": "결제",
                "since": "2026-11-05", "ticket": "", "title": "최소 주문 금액 검사에 배송비를 넣는다",
                "why": "쿠폰 거절 42건이 모두 배송비를 빼면 기준에 못 미치는 주문이다",
                "done": "배송비를 넣어 기준을 넘는 주문에 쿠폰이 적용된다"}],
 "deferred": ["검색 정렬 변경의 구매 전환 효과: 배포 6일째라 결과를 말하기 이르다"]}
```

When the user has no place of their own, lay the files out like this in the briefing folder, beside the item list, the queries and the alert ledger.

```
<briefing folder>/
  settings.md          settings file ("Settings file")
  issue-keys.md        label dictionary
  rounds/2026-11-08/   round folder, named by the decision day
    post.md            the post that was sent (report.html for an HTML report)
    carry.json         carry file
    sent.txt           address of the place it was sent to
```

A post sitting in a round folder does not mean it was sent. Confirm sending at the place it was sent to.

## Issue labels and trends

The numbers inside a round (`I-1`, `I-2`) are given anew each round, in order of impact. What points at the same cause across rounds is the label (`이름표`).

- Pick the label from the label dictionary (`이름표 사전`). Coin a new one only for a cause the dictionary does not have, and add it there. A label is lowercase English letters, digits and `-`, in the form `area-how-it-happens`.
- Coining a similar label for a cause the dictionary already has makes the same cause come out `신규` round after round.
- The first-seen day is the decision day of the round that first carried the issue. Write the same date in the dictionary and in the attribute, and never change it afterwards.

```markdown
| 이름표 | 영역 | 묶는 신호 | 처음 본 날 | 메모 |
|---|---|---|---|---|
| `checkout-coupon-reject` | 결제 | 결제 요청이 422 로 거절되고 사유가 쿠폰 조건 미달이다. 앱과 웹에 따로 잡힌 것을 합친다 | 2026-11-05 | |
| `delivery-tracking-empty` | 배송 | 배송 조회 응답의 목록이 비어 있다 | 2026-11-02 | 빈 값 처리를 고친 뒤 0건 |
| `app-bridge-noise` | 앱 잡음 | 화면 전환 때 남는 오류 기록 두 가지 | 2026-10-30 | 사용자 영향 없음 |
```

The dictionary's columns are label, area, the signals it gathers, first-seen day and memo.

Split issues by cause.

1. Merge the same error when the collection tool merely caught it separately in different groups, as it does for app and web or for each device type. Groups in which each incident lands once do not overlap: add their counts. When one incident is caught in two groups together, do not add: count it once, as incidents, and attach the other group as a link only. Adding inflates the count and attaches `· 증가` wrongly. A label whose dictionary entry gathers several groups adds them, unless its memo says one incident is caught in both. Only for groups the dictionary does not settle: if you could not tell whether one incident sits in both, do not add; give the count of each group side by side, find out once, write the answer in the dictionary's memo and follow it in later rounds.
2. Split when the symptom is the same but the error code, the response status or the failing step differs. For the same failed order, a timeout and a rejection by the server are different issues.
3. With the cause unknown, split by the most specific signal you can see. Do not merge because the hypothesis is the same.
4. Noise without user impact goes into one issue. Other errors without a label of their own, watched only because fewer than 3 users met each code, go into one issue too. Split one of them out when it reaches 3 or more users or appears two rounds running. A failure in a core flow such as payment or login is not gathered, however few users met it; carry it by itself.
5. When two later turn out to have one cause, merge them and write on the merged one 「`search-timeout` 을 합침: 근거」.

The state of a whole area is read from the area total. Issues are split by cause, so each share gets smaller and the finer the split, the lighter it all looks. Put one line of totals per area before the issues.

The number of users affected leaves out test accounts and internal users. If they could not be told apart, write 「내부 사용자 미확인」 beside the number. The 3 users of the split rule are counted the same way.

Attach the trend by matching labels against the previous round.

| Trend | When |
|---|---|
| `신규` (new) | The previous round has no such label, and neither has the dictionary. On a rerun, a label whose first-seen day in the dictionary is this decision day is still `신규` |
| `지속 · N일째` (ongoing, day N) | It was there in the previous round too. N = this decision day − first-seen day + 1 |
| `재등장` (reappeared) | It was at 0 for a while and came back: absent or `해소` in the previous round, and in the dictionary |
| `해소` (resolved) | It was there in the previous round and is 0 now. An issue fixed mid-round that has been at 0 since the fix counts too |

- At 1.5 times the previous count or more, append `· 증가`; at half or less, `· 감소`. For example `지속 · 5일째 · 증가`.
- Get the day number by subtracting dates, not by adding 1 to the previous round's number. It then stays right when rounds were skipped.
- Carry `해소` once, in one line with the title, the previous and the present count, and what was changed. Drop it the round after. Planting it with count 0 tells the next round it was already carried.
- For an issue fixed mid-round write both, as in 「108건 → 고친 뒤 0건」, and plant the 0 from after the fix. If even one case came after the fix, it is not `해소`.
- An issue that fell to 0 with nothing changed keeps the label, and its line says so: 「6건 → 0건 (바꾼 것 없음, 다시 나올 수 있음)」. It must not read as fixed, and a `변경형` follow-up on it stays open.
- When an issue that was `재등장` goes on, the N of `지속 · N일째` includes the quiet days. Leave the first-seen day alone, note the day it came back in the dictionary's memo, and write both: 「지속 · 9일째 (11-07 재등장)」.
- A label kept in the dictionary and watched, but at 0 this round, is listed by name under 「조용한 것」 (quiet). Left out silently, nobody can tell whether it was looked at or forgotten.
- An issue whose count could not be queried is not treated as 0. Do not attach `해소`; write `조회 실패` and leave the planted count empty.
- A cause written as `가설` comes with its basis and a way to verify it. If the way to verify is as blurred as 「기록을 확인한다」, do not carry the hypothesis. Once verified, raise it to `확인됨` in the next round.

## Follow-ups

A number `FU-<number>` never changes once given and is not used again after closing. A new follow-up takes the largest number among open and closed ones, plus 1. Numbers get copied into chat rooms and task trackers, so a number that changes ends up pointing at a different job.

| Field | Value | Changes |
|---|---|---|
| Priority | `P0` start today, `P1` this week, `P2` when there is room, `P3` backlog | It may. In the round it changes, write `P1→P0` beside the status and the reason in 「왜」 |
| Owner | A team or a role | Set at registration |
| Status | Table below | Every round |
| Registration day | Decision day of the round that registered it | Never |
| Kind | `조사형` (investigation: find the cause, or watch whether it comes back), `변경형` (change: fix code or configuration) | Never |
| Ticket | The number in the task tracker, empty if there is none | When it gets tied to a ticket |

- Write the title as a task that ends in its verb, as in 「최소 주문 금액 검사에 배송비를 넣는다」. The done-condition is set once at registration and then left alone. A done-condition ending in 「개선한다」 or 「검토한다」 cannot be told finished from unfinished, so do not write one.
- Rewrite 「왜」 every round with this round's numbers and leave no stale number in it. Last round's 「왜」 is read to learn which signal the follow-up rests on.

| Status | When |
|---|---|
| `신규` (new) | Registered for the first time this round |
| `미착수 · N일째` (not started, day N) | No trace of a linked change or ticket. N = this decision day − registration day + 1. Make it stand out when the priority is `P0` or `P1` |
| `진행` (in progress) | A linked change is open, or the ticket is in progress |
| `닫기 후보` (close candidate) | For `조사형` only. The signal that 「왜」 rests on is at 0 for the first time this round |
| `완료` (done) | Closed by doing the work: the merged change is visible, or data confirms the done-condition is met |
| `종결` (closed without work) | A `조사형` that is still at 0 in the round after `닫기 후보` |

- Plant only `미착수` in the attribute. The day number goes in the visible text alone.
- If the signal comes back in the round after `닫기 후보`, move the follow-up back to `미착수` or `진행`.
- A `변경형` is not closed because its signal is at 0: a signal that vanished is not a fix. Close it as `완료` only when the merged change is visible. A change that was merged and then reverted does not close it. If you close it without having confirmed the deploy, write 「병합 (배포 미확인)」 as the ground for closing.
- When the signal of a closed follow-up comes back: if the same done-condition is broken again, reopen the same number as `미착수` and write 「재개」. If different work is needed, make a new number and write `관련 FU-07` in 「왜」.
- This report does not create tickets. If a number shows in the title of a change or in the task tracker, tie it in the ticket field.
- Do not use merge time as deploy time. One day had 8 merges, 4 production deploys and 1 revert. In a round where the deploy record could not be read, write 「병합 (배포 시각 아님)」.
- Group the open follow-ups by priority, and inside a group put `신규` first, then the oldest. Lay out those closed this round in a table of number, status, task and ground for closing; fold away those closed earlier. A closed line keeps its number: the next number comes from there, and an issue's 「후속」 points at it.

## When the previous round cannot be read or a source is missing

| What happened | Do |
|---|---|
| There is no previous round: this is the first | Skip `carry_state.py`. Every issue is `신규` with this decision day as its first-seen day, and follow-up numbers start at `FU-01` |
| The previous output has no planted values (it predates the template) | Copy the values of the last old output into a carry file once and use that as the previous round. After one round in the new template it is not read again |
| The previous output could not be read at all | Give out no new number, and say so in the notes: a new one could collide with a number already used. Attach no changes and no trends either |
| One source could not be queried | Do not stop; issue the round with the rest. A round refreshed in part is still a round, so it joins the pile |

Write a round with a missing source like this.

- Name the source that was not refreshed at the very top, beside the heading of its section, and in the first line of the notes.
- A figure that was not refreshed is written `조회 실패`, and its planted value stays empty so the next round computes no change from it. To show last round's value for reference, keep it out of the place of this round's value and write it apart, as in 「지난 회차 96.4%」. The summary at the top uses only numbers refreshed this round.
- When one source alone is queried again, keep the period that was set at first. Values of different periods do not mix in one post.
- Do not write what could not be queried as "none". A follow-up whose signal could not be queried does not move to `닫기 후보` or `종결`. If the change record could not be read, do not write that no change was merged: leave the status as it was last round and say it was not refreshed.

## Running the same round again

If the round folder holds the address of where the post was sent, this is the same round being run again. Do not put up a new post; replace that one.

1. First see whether you are allowed to edit that post. If not, tell the user to ask its owner for permission, and stop.
2. Download the post and its comments as they are now into a new folder and work from that. Do not trust a copy downloaded earlier.
3. Copy the sentences a person edited by hand into the round folder's post and carry file first. Skip this, and the regenerated post overwrites what the person changed. Edit requests made in comments are copied along only when they sit on a draft that the report's owner alone sees. Comments on a post that many people see are read for reference only; tell the user which comments are there. A scheduled run does not act on requests in comments and lists them in the notes.
4. Give the round before it as the previous round. Given the output of the same round as the previous one, the script says the decision days are equal and exits 2. Forcing a match by changing the date moves everything one round ahead: `신규` becomes carried-over, `닫기 후보` becomes `종결`, and `해소` becomes already carried. Keep what the first run handed out, which the script does not know about: a follow-up registered then keeps its number, and a line already in the alert ledger is corrected, not added again.
5. Regenerate, check, then replace the same post. If the check reports mismatches that come from the person's edits, work out what changed before you fix anything.

- Where body and images go up as one bundle, replacing swaps the whole bundle: upload without the images and the images that were there are gone. Keep a copy in the briefing folder of any image that cannot be downloaded again. If the live post has an image the copies lack, do not upload; tell the user.
- A document kept at one address and rewritten every round (a status board, a running log) is replaced in this order every round. The live post is then itself the previous round, so in step 4 give what step 2 downloaded as the previous round. If nothing changed, leave the document alone and say so. Do not upload again just to change the date.

## Settings file

What differs from briefing to briefing is not written into the skill; it goes into the settings file of the briefing folder. The sources of metrics are already on the item list, so this file holds the sources that are not metrics (the change record, the task list, chat rooms, meeting documents) and what the owner of the report decided.

```markdown
# 서점 주문 운영 점검 설정
확인한 날: 2026-11-01 · 확인한 사람: 보고 담당

## 출처
| 무엇 | 어디서 | 메모 |
|---|---|---|
| 변경 기록 | 주문 서버 저장소의 병합 목록과 운영 배포 기록 | 병합 시각과 배포 시각이 다르다 |
| 주간 회의 문서 | 팀 문서함의 주간 회의 폴더 | 맨 위 요약은 자동으로 만든 것이다. 숫자와 결정은 사람이 쓴 본문에서 읽는다 |
| 상담 집계 | 안 씀 | |

## 주인이 정한 것
| 날짜 | 사례 | 정한 것 |
|---|---|---|
| 2026-11-04 | 시험 계정으로 넣은 주문의 쿠폰 거절 12건 | 이슈에는 싣고 영향받은 사용자 수에서는 뺀다 |

## 기본값
- 대화방은 공개된 곳만 읽는다.
- 시험 계정만 겪은 다른 오류도 위 사례처럼 다룬다. 사례 하나를 넓힌 풀이다.
```

Its sections are 「출처」 (sources: what, where, memo), 「주인이 정한 것」 (decided by the owner: date, case, decision) and 「기본값」 (defaults).

- If the file does not exist, make an empty template, look for candidates, fill them in and show the user. Keep only what the user confirmed.
- The top carries the day of confirmation and who confirmed. If that is more than 3 months ago, or the team changed, ask whether to confirm again.
- Write a source that is not used as 「안 씀」. Left empty, nobody can tell not used from not found yet.
- The memo holds the pitfalls met at that source. If a round turns up a new source, or one that proved useless, ask whether to change the settings file.
- When sources give different values for the same number, say in the post which one was used.
- Write what the owner decided with its date and its case, as given. A reading that widens a few cases into something like a rule was not decided by the owner, so it goes under 「기본값」.
- When a similar new case comes up, hold it against the recorded cases, but ask which way to go.
- A scheduled run does not ask what this section says to ask. It goes by what is written and by the defaults, and lists in the notes where a default was used and what needs to be asked.
- A default changes when the user says so. A private chat room is read only when the user wrote it into the settings file and said to read it.

## Scripts

```
python3 scripts/carry_state.py rounds/2026-11-08/report.html --day 2026-11-09
python3 scripts/carry_state.py rounds/2026-11-08/report.html --check rounds/2026-11-09/report.html
```

| Command | When | Prints | Exit code |
|---|---|---|---|
| `carry_state.py <previous output> --day <this decision day>` | Before writing | The previous values; per issue the trend to attach and the counts at which to write `· 증가` and `· 감소`; the fields and day number of each open follow-up, its done-condition and last round's 「왜」; 「다음 번호」 (the next number); 「미룬 것」 | 0 read; 1 no planted values, or something was caught while reading |
| `carry_state.py <previous output> --check <this output>` | Before sending | The difference of each key figure, the trend of each issue, the status change and day number of each follow-up, 「어긋난 것」, 「살펴볼 것」 | 0 nothing mismatched; 1 something mismatched |

- On bad input the script prints the reason and exits 2. Decision days of the previous and the present round that are equal or reversed count as bad input.
- An output is given as an HTML file or as a carry file (`.json`). The previous and the present one may differ in form.
- When the previous output holds bad values, `--check` also prints 「지난 회차를 읽다가 걸린 것」. That section does not count toward the exit code. Reading the same file with `--day` prints them under 「읽다가 걸린 것」 and exits 1.
- 「어긋난 것」 (mismatches) are the places where the carry-over breaks. Fix them and run again.
  - A key figure or an open follow-up of the previous round is missing.
  - A new number does not exceed the largest number of the previous round; a closed number was used again, or the largest number went down.
  - A registration day, a kind, or an issue's first-seen day changed.
  - Something carried over was written as `신규`.
  - A `변경형` was moved to `닫기 후보` or `종결`, or a follow-up went to `종결` without passing `닫기 후보`.
  - A field holds a bad value (date, number, status, kind, the form of a label or a number, a name that appears twice).
- 「살펴볼 것」 (worth a look) may stay when there is a reason: an issue or a closed follow-up of the previous round is missing, `해소` was carried twice, `닫기 후보` is in its second round, something closed was reopened, a key figure is there that the previous round did not have.
- The script does not read the label dictionary. Whether a label the previous round did not have is `신규` or `재등장` is decided from the dictionary.

## Output shape

The order is key figures, issues, follow-ups, deferred, notes.

```
{보고 이름} · 판정일 2026-11-09 (월) · 지난 회차 2026-11-08
갱신하지 못한 출처: {출처} `조회 실패` ({까닭})

{영향이 가장 큰 사실 하나를 숫자 하나와 함께 한 문장으로}
지금 필요한 한 가지: {열린 후속 작업 하나를 동사로 끝나는 한 줄로} (FU-10)

핵심 수치
| 이름 | 이번 | 지난 회차 | 증감 |

이슈
영역 합계: {영역} 70건 (지난 회차 42건) · {영역} 0건 (지난 회차 6건)
I-1 `지속 · 5일째 · 증가` {제목} · 70건 (지난 회차 42건) · 후속 FU-07
- 확인된 사실: {데이터로 확인한 것만}
- 가설: {원인} (근거: {근거} · 검증: {검증 방법})
해소: {제목} 6건 → 0건 ({바꾼 것})
조용한 것: {이름표}, {이름표}

후속 작업 · 열린 작업 3 · 이번 회차 완료 1
| 번호 | 우선순위 | 상태 | 종류 | 담당 | 작업 | 왜 | 완료 조건 |
| FU-10 | P0 | 미착수 · 2일째 | 변경형 | 검색 | {제목} | {이번 숫자로 쓴 까닭} | {등록할 때 정한 것} |

이번 회차에 닫힌 것
| 번호 | 상태 | 작업 | 닫은 근거 |

미룬 것
- {후보}: {까닭}

덧붙임
- {주의할 점과 출처. 이번 회차 것으로 새로 쓴다}
```

- If every source was refreshed, drop that one line. A section stays even when it has nothing in it: removed, the rounds become hard to compare.
- 「지금 필요한 한 가지」 (the one thing needed now) names one of the open follow-ups, with its number.
