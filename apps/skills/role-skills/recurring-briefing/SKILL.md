---
name: recurring-briefing
description: Builds metric briefings, news posts and operation checks that go to the same place every day or week, shows broken items openly, cuts false alarms and repetition, carries over open issues from the last issue, and sets alert thresholds. Use it to design such a report, to run today's, to correct one already sent, or to review alerts. Not for a one-time analysis or report, for diagnosing one alert, or for scheduling the run itself.
---

# Recurring briefing

A post sent to the same place every day or week stops being read in two ways. Alerts that fire on uneventful days teach readers to skip the day a real one fires, and a day with nothing to say gets padded until it reads like yesterday's. So flag only what is cut off or outside its usual range, send a short edition when nothing is new, and take the previous edition's open items over by script, not from memory. Not for a one-off analysis or report, the diagnosis of one incident, or scheduling the run.

One sending is a round (`회차`). A round is named by its decision day (`판정일`), the last day whose data is complete.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- The scripts and files of this skill are your tools. Run them yourself when you can. Where nothing can be run, do the same check by reading and arithmetic, and say once what stayed unchecked. In what you tell the user to do, do not write as if they had this skill's scripts, its files, or the files its steps produce. When they ask for a command or a tool itself, give it and say that it needs this skill's scripts.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## What to read

Read the file for the kind before you query or write.

| Kind | Question it answers | What it carries | Read | Scripts |
|---|---|---|---|---|
| Monitoring briefing (`감시 브리핑`) | Is anything cut off or outside its usual range? | Value and verdict of every item on the item list, from daily values. The reader decides whether a flagged item is a problem | `references/monitoring.md` | `scripts/band_check.py`, `scripts/mix_effect.py` |
| Insight post (`발견 소식`) | What should we try this week? | One finding and one action, from the funnel's last 7 days against the 7 before. The reader picks one thing to do | `references/insight.md` | `scripts/mix_effect.py` |

- Designing a briefing, setting or revisiting an alert threshold, reviewing past alerts, adding an item: `references/monitoring.md`.
- A recurring post that uses no metrics, such as a weekly news digest: the rules below, with the weekday table and the short edition of `references/insight.md`.
- A report that takes key figures, issues and follow-ups over from the previous round (an operations check, a weekly status), or a round already sent that is run again: `references/carry-over.md` on top of the file for its kind, with `scripts/carry_state.py`. The previous round's output is then an input.

## Inputs

- Where the post goes, how often, and what its reader does after reading it.
- Monitoring: the item list and the saved queries. If they do not exist, build them first ("Files of a briefing" in `references/monitoring.md`).
- Insight: the weekday table and the funnel queries.
- The posts sent to the same place in the last 4 weeks; for monitoring, the alert ledger too.
- The decision day. If the user names a date, use it, and say so when that day is not complete yet.

A briefing's files stay where the user already keeps them, otherwise together in one briefing folder. Not in the skill folder, which an update overwrites, nor in a temp folder, which gets wiped.

## Procedure

1. Settle the kind and the run mode.
2. Read the item list or the weekday table, then the past posts.
3. Query fresh, all items in one batch. One at a time makes the reader wait that much longer.
4. List whatever could not be pulled under 「판정 불가」 (no verdict), each with its reason.
5. Monitoring: judge with `scripts/band_check.py`, then investigate the cause of the flagged items only. Investigation takes time, so none goes to normal items. If a combined ratio moved, split it with `scripts/mix_effect.py`.
6. Insight: choose up to 3 places to look, narrow the cause, and keep only what survives counter-evidence.
7. Write. On a day with an alert, add one line per alert to the alert ledger.

| | Scheduled run | Direct request |
|---|---|---|
| Scope | The whole item list. Insight: that weekday's one topic | What was asked; everything if nothing was specified |
| Length | Insight: 1 finding-and-action pair | Insight: up to 3 pairs |
| Questions | None. Run to the end and send | Show the post before sending and ask |
| Failure | Carry what worked and name the items that failed | Same |

## Rules for every post

- Query again every time. Do not reuse yesterday's values or a number from earlier in the conversation: the refreshed value is what the post is for. A value read from an earlier post serves only to compute a change or a trend.
- Use only days whose data is complete. Today's row is low because loading has not finished, so it is not raised as an anomaly. A metric that waits for a conversion ends on the last day whose wait is over: with a 24-hour wait that is the day before yesterday. Including yesterday makes the rate come out low.
- Give every ratio its denominator, and a difference between ratios in %p. `24.1%` alone may be 27/112 or 2,700/11,200, and the reader cannot tell how much it wobbles.
- Do not skip silently what could not be pulled: a reader who is not told assumes everything was looked at. Do not fill the gap with an estimate or the previous value. Write one of three:

  | Label | When |
  |---|---|
  | `조회 실패` (query failed) | Expired permission, a query error, or a message that should be there is missing |
  | `측정 안 됨` (not measured) | The value is not in the data. Say where one would have to look |
  | `조회 방법 없음` (no query yet) | It is on the list, but no query for it has been obtained |

- Mark each cause with how far it was checked, and keep fact, confirmed cause and guess out of one sentence.

  | Label | When |
  |---|---|
  | `확인됨` (confirmed) | Checked directly and it held: an experiment result exists, or the time and scope of a change such as a deploy or an outage match exactly |
  | `유력` (likely) | Same direction across several groups and periods with no counter-evidence, but no direct check was possible |
  | `가설` (hypothesis) | Everything else |
  | `원인 미확인` (cause not found) | The known candidates were checked and none fit. Write what was checked and what has not been looked at yet |

- Moving together is not a cause. 「찜을 많이 한 사람이 주문도 많다」 does not make 「찜을 늘리면 주문이 는다」.
- Do not say the same thing again. Before writing, read the posts of the same weekday from the last 4 weeks. A level change already announced, or a conclusion identical to last week's, shrinks to one line. The exception is a carry-over report: ongoing issues and open follow-ups appear every round, with this round's numbers.
- Leave out what another alert in the same place already covers. Pull it in as one line only when it is needed as evidence.
- Try a new alert threshold on the past 14 days first and count the days it would have fired. Most days should fire nothing; one threshold in real use fired on 2 days of 14. Lowering a threshold to make it fire more often makes ordinary days fire daily.

## Blanks in a draft

In a draft that a person will finish, a value that no source can supply and the person has to enter stays as `[빈칸: 무엇을 넣을지]`, naming what goes in: `[빈칸: 고객센터 주간 집계의 환불 처리 건수]`. Do not invent the value.

- In a direct request, list the remaining blanks when you show the draft. A value you tried to query and failed to get is `조회 실패` even in a draft.
- A scheduled run has nobody to fill a blank, so it leaves none: it uses one of the three labels above.
- Before sending, run `scripts/blank_check.py <file>...`. It prints the file, line and wanted content of each blank left, and exits 0 when none is left, 1 when some are. On 1 do not send the post as it is. A scheduled run replaces each blank with one of the three labels, checks again, then sends.

## Scripts

```
python3 scripts/band_check.py daily.csv --day 2026-11-08 --items search,cart,coupon_box
python3 scripts/mix_effect.py groups.csv
python3 scripts/carry_state.py prev.html --day 2026-11-09
python3 scripts/carry_state.py prev.html --check now.html
python3 scripts/blank_check.py draft.md
```

- `band_check.py` judges a monitoring briefing's daily values: it fills missing cells with 0 and holds each item against its same-weekday median and band, with weekly totals and weekly ratios.
- `mix_effect.py` splits the move of a ratio combined over several groups into a composition effect (`구성 효과`: the groups' shares changed) and a within-group effect (`내부 효과`: the rate inside a group changed).
- `carry_state.py` reads the values planted in the previous round's output and gives each trend, day count and the next number (`--day`, before writing), then checks that this round's output took them over (`--check`, before sending).

Copy bands, verdicts, trends and day counts from the script output instead of working them out by hand: only the same formula every day lets yesterday's verdict be compared with today's. All four exit 2 with the reason on bad input; columns, verdict values and exit codes are in the reference of the kind.

## Output

Write the post in the language of the request, Korean by default. Verdict values, status words, section names and labels shown in backticks, in 「 」 or in a template block are the fixed shape of the result: copy them as written. The template for each kind is in the section "Output shape" of its reference.
