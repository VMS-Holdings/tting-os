---
name: agent-contracts
description: Decides what an agent does on its own and what it must ask first, runs hard-to-undo writes on live systems (configuration changes, bulk edits, sends, data loads) from an approved plan and checks that they took effect, sets the conditions and stop points of work that runs for hours unattended, and writes the prompt of a sub-agent whose output another agent reads. Also use it when a hook or CI check blocks you and you consider bypassing it, when a write timed out and you must decide whether to send it again, or when a sub-agent returns an empty result. Not for measuring output quality (agent-eval), reversible local edits and commits, or read-only lookups.
---

# Agent contracts

For an agent that works without a person approving each step: when to act and when to ask, how a hard-to-reverse write gets approved and checked, what holds a run of hours to what was agreed, and what a subagent returns to the agent that reads it. It does not route around a check or a refusal, does not take words said before a plan existed as approval of a write to a live system, and does not report "sent" or "the job succeeded" as done.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- The scripts and files of this skill are your tools; "For every task" at the end says how to use them, also where nothing can be run. Do not tell the user to run them or to open this skill's files, and do not write as if they had them.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## Tasks

Read the file for the task from start to end before acting.

| Task | Read | Script |
|---|---|---|
| Deciding at a fork whether to act or to ask the user. Writing approval criteria into an agent's instructions. A hook or CI check blocks the work | `references/act-or-ask.md` | none |
| A hard-to-reverse write to a live system: creating or changing production settings, editing many records at once, a send that reaches users, loading or migrating data. Also a write that timed out, and "it was approved earlier" | `references/guarded-write.md`, then in `references/write-kinds.md` the table row and the section for this kind of write | `scripts/guard.py` |
| A run of hours with nobody watching: mass reprocessing, a backfill, a long install or onboarding, work that stops and resumes over days. Also picking up a run that was interrupted, and checking whether a job that reports success recorded everything | `references/long-run.md`, and with it: `references/progress-file.md` when writing the progress file or when the script exits 3; `references/batch-runs.md` when the targets go out as batch jobs; `references/setup-runs.md` for an install or onboarding with many steps, some of them a person's | `scripts/longrun.py` |
| Writing the contract (the prompt text) for a subagent whose output another agent reads. Dividing work among agents | `references/subagent-contract.md` | none |

Two rows can apply to one job. An unattended run that writes to a live system follows the long-run file, which names the parts of the guarded-write files that apply to it. The request sent to an independent verifier during such a run is a subagent contract.

## Rules for every task

### Which rule wins

1. A standing instruction of the user or the project about when to confirm (for example "confirm before implementing a change"). Follow it: this skill, in this file and in the task files, decides only where such instructions are silent. The agent that talks to the user carries it out, before it delegates. Such an instruction decides when to ask, not how a write is checked: with confirmation waived, the fingerprint comparison, the one-item first write and the read-back all stay.
2. The task file, for its own kind of work: what to ask and how many questions at once, which actions need approval or consent, what its status words mean.
3. The rules below.

### Who asks

Asking and collecting approval belong to the agent that talks to the user. An agent whose output another agent reads has nobody to answer it: it does not ask, it runs on the defaults written in its contract, and it records each assumption in its output. A default is not an approval: an action that needs one and has none is left undone and reported.

### What needs approval

Check two things for each action: can it be undone, and does it reach anyone else.

- Undoable and reaching nobody (a branch, a commit, a draft, a local file): do it in the turn it was requested.
- Hard to undo, or new in someone's inbox, or left in a record others read: get approval first. A hard-to-reverse write to a live system always falls here.
- Reading and investigating need no approval.

### What to ask

Stop and ask only when both hold:

1. The action cannot be undone, or a wrong guess leaves a change the user does not want.
2. Investigation cannot answer it. Authority, policy and preference are not in the code or the data.

What can be looked up is looked up, not asked. Put the questions that remain into one message, each with a proposed default or with candidates and the evidence for them, so the user only corrects.

### How approval is asked

The user's part is one word, yes or no. Show the thing itself (the draft ticket, the message and its recipients, the plan) and say which steps follow approval. Once approved, finish those steps without asking again. A request that contains 「만들어서 알려 주세요」, 「번호를 주세요」 or 「먼저 ~해 주세요」 hands the work back to the user. If the user refuses, say which options remain and stop.

### What approval covers

Approval covers what was shown or named when it was given, and nothing more.

| Action | Approval is bound to |
|---|---|
| A review request, a ticket, an announcement, a merge, a deletion | What was shown (the draft, the recipients, the target) and the steps named with it |
| A hard-to-reverse write to a live system | The fingerprint (`지문`) on the plan, for one execution |
| An unattended run | The run label (`run_id`), the counts and the gates written in the progress file |

- A request made twice or more, or 「확인했으니 진행해줘」, is approval of the action it names. Do not ask again. A hard-to-reverse write to a live system is the exception: there such a sentence, 「묻지 말고 해」 included, settles what to do, so do not ask that again, but the plan and its approval still come. The sentence was said before there was a fingerprint to bind it to.
- An unattended run gets its approval once, at the start. If the user approved then that the run goes on to apply without a person once verification passes, that is the approval for those writes. A write outside the label, counts and gates on file stops the run and needs a plan of its own. If apply was not approved at the start, the plan is presented before the apply step.

### Done, failed, unknown

A success response, a job status, an output file that exists and an empty result are not evidence.

- Done: only after reading the system back or counting the records, when they match what was sent or targeted. If they differ, report the difference.
- Failed: only when the system refused and a re-read shows nothing changed.
- Unknown: neither could be established. No answer came, the read-back was not possible, the tool for the check was missing, or a query returned nothing and nobody confirmed that its target exists. Report it as unknown and say what was not checked. Do not round it to done or failed, and do not send or run again before reading again.

Each task file gives the fixed words for these (`결과 모름`, 「미확인」, a `gaps` entry with a `reason`, a 「확인 필요」 item).

### State comes from the system

Judge the current state from what was just read from the system, and the conditions from the approved plan or the progress file. Local files, saved responses and the memory of the conversation do not change when the system does.

### Where work stops

Work stops in three places and does not stop to ask between them:

- at a question that passes both tests under "What to ask" (an unattended run finds these forks and asks them all before it starts);
- at an action that needs approval and has none;
- wherever the task file says to ask, to wait or to stop: a first-result check, a consent during an install, a failing baseline test, a state that cannot be read, the first failed or mismatched write of a plan, a stop condition of an unattended run, the attempt limit of a subagent.

A block is not routed around. A failing check, a permission error, a rejected value, a stop condition or a refusal is reported as received: no other route, no other environment, no substituted value, no loosened condition, no edited or skipped check. A detour is an action that needs approval: ask before taking it. Saying so afterwards does not replace permission.

Stopping leaves what exists in place. Report what is done and what remains. Do not delete or roll back what was already made: undoing is an action of its own, decided by the user and approved the same way.

## For every task

- Write the output in the language of the request, Korean by default. Labels, verdict values and templates given in Korean in the reference files are the fixed shape of the output: copy them as written.
- Keep the files the scripts read (saved reads, requests, the progress file) in the user's working folder, where they outlive the session.
- Both scripts only read files and compare or count; `longrun.py tick` also updates the progress file. Neither calls a system. `--help` lists the subcommands and `<subcommand> --help` their flags. Run them yourself. Where nothing can be run (a plan written ahead of the work), do not work out a fingerprint, a progress line or a verdict by hand: put the exact command in its place, say once that it was not run, and write the rest in full. Whoever carries out the work fills the value in before anything goes out for approval; it is not a request for the user to run a script and paste its output.
- When an approval or a step only a person can take is still open at the end, the report closes with it: the draft and the words that grant the approval, or what the person has to do and when. When nothing is open, add nothing. A report template with its own line for this (`사람이 할 일:`) keeps that line, filled in as the template says.
