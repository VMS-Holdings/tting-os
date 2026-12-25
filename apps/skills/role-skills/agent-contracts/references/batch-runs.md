# Mass reprocessing and backfill

Read this after `references/long-run.md` for a run that splits its targets into batches and submits them as jobs: reclassifying millions of books, recomputing the coordinates of hundreds of thousands of delivery addresses, regenerating past receipts in a new format. It adds what holds only for such runs.

## Before starting

- Confirm that the criteria to run with (classification definitions, conversion rules) are deployed. Measured against the criteria from before the deployment, the unit cost differs from the main run's.
- Take the settings from the one place production uses now. Copying the settings of an earlier run silently carries along what was changed then, and the run goes with another model.
- Check again in the documentation the premises that may have changed meanwhile: the hours when a discount applies, the features supported.
- Do not edit queries and run settings by hand. Generate them from one settings file. A rollback run with a query that still carries another run's name deletes that run's records. The generator fails if an unfilled placeholder is left, and the runner asserts the run label and the count again at execution.
- Submit a long query and poll its status instead of holding on to it. Some command-line tools cancel the query when re-authentication comes up while they wait.
- A run launched to fit a window, such as discount hours, is launched 10 minutes after the window opens. Do not launch a small trial in the last hour of a window; wait for the next one. The script returns `계속` anywhere inside a window, even just before its end, so the launcher keeps these margins.
- If records written directly into the main store do not go through the usual publishing path, the stores built from them (a read copy, a search index) keep the old values. Put in the first question whether to run with publishing on, or with it off and a separate apply at the close, and who runs that apply. With publishing on, watch the count of publish failures during the run. Some publishers swallow failures and keep going, and what is lost that way is not filled in by running again.

## The state of a batch

The submitter records for each batch its state (waiting, running, done, failed, cancelled, expired), its attempt count and its job number in a durable place outside the session. The state decides whether the batch is sent again.

| State | Send again? |
|---|---|
| Failed | Yes, up to the agreed number of attempts |
| Cancelled | No. A person or a stop condition stopped it |
| Expired | No. The part that finished is already billed, and sending the same batch again pays for that part twice |

- Items left by an expired batch go out in a new round. The query that selects targets leaves out what is already recorded, so only the remaining items come up. Items left by a cancelled batch go out in a new round once the reason for the stop is resolved.
- Each round (small trial, main run, retry) gets a fresh place for its state. Where the state of an earlier round is left, the submitter does not read the target list again and continues the earlier round.
- An authentication failure does not count as an attempt. Save the state and exit; after logging in again, launch with the same command.
- One failed status query does not end the submitter.
- If the submitter died, launch it again with the same command. It continues from the state.
- A dry run that only prints what would be sent leaves no state.
- The lines above describe a submitter built to this table. Before relaunching one you did not build, or pressing a console's resubmit button, find out what it does with each state, from its help, its code or a dry run. A button for failed and expired batches together sends the expired ones whole.
- A batch that expired was too large for its time limit at the speed the run really had. Size what goes out next, the retry of a failed batch included, so that one batch finishes well inside the limit at the measured throughput. After a rate-limit failure send the batches one after another, not together.

## How to count

- With rows it may not write mixed in, one tool ends a small job as successful with only the failure count raised, and leaves a large job in the running state, looking slow. Either way, do not read the state: count the records.
- Some tools do not move a job's "incomplete" count until the job ends. Do not read that number as progress.
- Do not count the lines of the output file. Count only the lines that hold a real response.
- If results are recorded all at once when a job ends, the bar rises in steps. A bar that stands still does not mean the run stopped.
- A failure that leaves an empty record is not filled in by a rerun, because that record is filtered out as already done. Delete such records with both conditions together, this run label and empty content, then put those items among the remaining ones. Without the label condition the delete also removes records that another run left empty on purpose. This deletion is approved in the first question, on the "Items not done" line.
- Count the remaining items at the end of every window. Items that return the same answer however often they are sent, such as responses refused for their content, are left out of the retry and recorded with `--exclude`.
- A verification script exits non-zero when it finds a mismatch. If only the text differs and the exit code is the same, later steps walk past the mismatch. Items shown for information are not counted as mismatches.

## Two ways to write the results

Which way to take is decided in the first question.

- Write straight into the main store. Have the results of the small trial verified independently before the main run (section 6 of `references/long-run.md`). With one defect, do not launch the main run. Deleting empty records, under "How to count", belongs to this way.
- Collect the results separately, verify them, then move them. In this order:

1. Run the full verification on the collected results. If any mismatch counter is not 0, stop.
2. Hand them to independent verification (section 6 of `references/long-run.md`).
3. Run the consumer's query over the main store and the collected results combined, and see that the new values are read. If the number of items not read is not 0, stop.
4. Run the verification again just before moving. Newer records may have appeared in the main store meanwhile.
5. Write the moving query so that running it several times gives the same result.
6. After moving, check in the main store the count, that no target has two records, and that the newest record of each target is this run's. Then run the consumer's query again.
7. A rollback is decided by a person and then deletes by run label. Let it run only when the count for this label in the main store equals the count in the collected results.
