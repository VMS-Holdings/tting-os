# Measurement defects and the ledger

For a number that stepped, spiked or broke, two sources that disagree, data you have not used before, and starting or updating the ledger. SKILL.md says what the ledger is and when it is read.

## Starting and keeping a ledger

- One ledger per data source. It lives in the repository or document folder that handles that data. If you do not know where, ask the user.
- Start one from `references/ledger-template.md`, which has the three tables with their column headers. Its rows only show how an entry is written: replace them with the data's own entries.
- A ledger holds only what someone ran into, so it is never complete. For a step that is not in it, first ask whoever owns the data whether the recording changed.

## When a number moved

Clear the causes in this order, and keep the elimination in the report.

1. `측정이 바뀐 날`: did the recording, the classification or the aggregation change at that date?
2. `세상이 바뀐 날`: was there a release, a campaign or a policy change at that date?
3. Does an independent second source show the same movement?
4. If it is still there, raise a change in behavior as a candidate.

- Steps come, most common first, from a recording change, a campaign or policy, abuse, and a real change in behavior. Behavior is the last candidate. While the step's date matches a ledger date, hold back the explanation "behavior changed".
- Compare with the same weekday one week earlier and four weeks earlier to tell a passing swing from a lasting change.
- If only the most recent stretch plunged, first check that the data has finished arriving and that attribution windows have closed (SKILL.md, "Define the number first").

## Defects to suspect first

Look for these when the ledger is empty or the data is new, together with the ones stated elsewhere: in SKILL.md the four rate defects, unique counts that do not add and a name that differs from its meaning; under "Two sources disagree" below, scope, time zone and ID system.

| Defect | How it goes wrong | Do |
|---|---|---|
| Partial first day | On the first day of a new column only some rows carry a value (9.1% on day one in one case). Symptom: the first day alone is far lower | Leave out the first day |
| Entry paths with different completion-screen rates | One path shows the completion screen 1–2% of the time, another over 90% | Keep them out of one denominator |
| Blocks that leave no record | An exposure stopped by a limit (a rest period, a frequency cap) leaves no event | Say that "people who missed it because of the limit" cannot be counted. Read reach and exposure counts as lower bounds |
| Two notations of "no value" | Some columns use NULL, others a string such as `UNSET`. Using the wrong one returns zero rows without an error | Count both notations before using the column as a segment. A column that is almost all empty (96.6% in one case) is not used as an axis; if it is, state the share that has a value |
| Total rows in a pre-aggregated table | Each dimension holds real-value rows and a total row (`all`). Leave out one condition and the value more than doubles | Select or filter the total row for every dimension |
| What gets into the denominator | Staff and test traffic (a bigger share the smaller the feature), blocked accounts, bots, things created automatically (over half of newly created items in one case). A row whose exclusion flag is NULL passes the condition silently | Exclude them and handle NULL (`COALESCE`). List the exclusions applied in the report, so that a reader can compare it with another analysis |
| Half a status condition | Filtering on the status value alone lets deleted rows in | Use status and deletion time as a pair |
| Filtering by a list | A list with parent-category IDs mixed in, used as if all were leaves, drops whole subcategories. Mixed letter case makes a filter remove nothing or everything | Decide first whether to expand to subcategories. Normalize case before filtering |
| Values that move | A current-state table gives different values for the same query run twice. A table whose deleted rows vanish cannot restore a past date. The last few hours and dates not yet final are incomplete | Give the as-of time. Read past dates from a table that keeps change history. Say that an incomplete stretch may still change |
| Several rows per person | Some tables, such as consent records, pile up several rows per person and do not cover all users | Take the denominator from a table with one row per user |
| Reused names | A campaign name is reused every month, and one name covers several targets | Filter by ID and give the ID in the answer. If the mapping has no entry, do not guess from the date: show the candidates and ask |
| Values built on an assumption | A cost converted at an assumed unit price is not the real cost. Attributes such as age and gender include estimated values | State the unit price, and that the value is an estimate, in the answer |
| Incomplete stretches | The first and last week of a weekly grouping have fewer than seven days. Two items being compared were exposed for different lengths of time | Say how many days each covers. With different lengths, say it is not a like-for-like comparison |

## Two sources disagree

When a tool's figure (an experiment tool, a pre-aggregated table, a dashboard) differs from your own count, write the two definitions side by side before asking which one is wrong. Then suspect these in order. Each one mismatches without an error.

1. Scope. Check whether the experiment tool counts only events after the trigger (the time the user was exposed to the treatment). If it does, the tool is right: behavior before the treatment does not belong in the metric. A direct count without that condition comes out three to six times larger (tool 63 and 30, direct 210 and 177). Recount with the event time after the trigger time. A pre-aggregated table and a recount from the source can differ in scope too, for example in whether indirect conversions are included.
2. Time zone. A table partitioned by UTC date and counted by Korean date is shifted by nine hours. Look here first when the gap is small (604 against 616). Check the time zone of every new source, and do not set a shifted figure beside other figures.
3. ID system. Two columns both named `user_id` but issued by different systems join without an error and match no rows; a different length or type gives it away. Join through a mapping table. An experiment tool may also record its subjects in several tables: using one of them puts the sample under a third.
4. Assignment recorded late. If the group value is stamped only on later events and is empty on the entry event, a failed assignment and unequal exposure between groups cannot be told apart.

- Match the sources group by group. A matching total proves nothing: tool 332 and 284 against a recount of 328 and 288 share a total and differ per group, and the effect is estimated from the per-group values. Set the effect and its significance under each source side by side: the choice of source can change the verdict.
- Check whether any user is recorded in both groups.
