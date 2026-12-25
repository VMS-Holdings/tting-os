# Installs and onboarding

Read this after `references/long-run.md` for work with many steps and a person's hands in between: installing a work tool on one person's machine from nothing, registering a new team or a new business partner in a system that is already running. It adds what holds only for such work.

## At the start

- First say in two or three sentences what will exist when it is finished (processes that stay up, costs) and where a person's hands are needed (things to do in a browser, waiting for an administrator's approval).
- Consent is needed for actions other people see (installing an app, inviting to a chat room, a test post) and for actions that change how this machine behaves (a global settings file, a background process, a login item). With the person present, get consent one action at a time, just before the step: say in one line what changes, show the diff or the file that will be created, and proceed on a yes. Only when the person will be away, collect these in the first question, one line each. If an action comes up later that was not consented to then, stop and wait.
- Do not press the user for a value they do not know. Use the default and list the fields left at their default in the closing report. A value the user states takes precedence over the value in the documentation: the person who operates the system knows better. The exception is a field that, left empty, silently falls back to the value of a target registered earlier (the owner, the queue where work lands, the on-call roster). Fill it in; do not leave it at a default. Left empty, the new target's work goes to someone else's owner.
- Where the install order or the commands differ between this file and the tool's documentation, the documentation is newer. Follow it and tell the user what differs. The rules on secrets and consent hold as written here even if the documentation says otherwise.
- Before a step that takes minutes, say that it will, and report as each item finishes. In a long step the user loses track of where things are.

## Secrets

These add to the rule in section 1 of `references/long-run.md`.

- Do not enter a value by writing it on a command line: it stays on the screen and in the shell history. Do not enter it with a command run inside the conversation either.
- Do not run commands that print values, such as `env` or `printenv`.
- The user opens and clicks through the screen that issues a secret. The agent does not operate that screen with a browser tool.
- A value that is not secret, such as an ID, may be taken through the conversation.

## Read the state of a step from the real thing

Before recording `끝남`, look at the real state: whether the file exists, where the link points, what the status command answers, whether the process is up, whether the login item points to this folder. These checks only read. They change and start nothing.

- What cannot be read (what the person did on a screen) is asked of the person.
- When a read says "none", suspect the query's default filter and its page size first. A default that filters out automated accounts or returns only the first page reports what exists as missing. That something was readable with your permissions is no evidence that the registered account can read it.
- Signs that another install may be there: the process is up but there is no state file, or the login item points to another folder. Stop and ask before touching anything. Some installers overwrite without a word.

## Do not overwrite what exists

- Copy a settings file from the example only when none exists.
- If a file already sits where one is to be placed, get consent and move it to `.bak`. If the folder to download into exists and has another origin, show it and ask.
- In a registration, add only the new target's files and do not change the files of existing targets. Do not register an entry that collides with another target's registration, and say why. If the registration works without that entry, leave it out and continue.

## Measure the baseline before changing anything

Before filling in any settings, run the tests as received, on a clean copy, in the background. Write the output to a log file and leave `exit <code>` as its last line. The result then survives the end of the conversation.

| Log file | Meaning |
|---|---|
| The last line is `exit 0` | Passed |
| No file | Run it again |
| A file without an `exit` line | It may still be running. Check first whether the test process is alive, and run again only if it is dead. If the process cannot be seen, look again after 1 minute and run again if the file size has not changed; wait longer for tests that run long without output. Running again while it runs deletes the copy and breaks both |

If tests fail, do not fix them. Name the failing tests and ask whether to continue. Do not change the tool's code to make it fit; where the documentation and the behavior differ, report it.

## Example values left in the settings

- A value that is still the placeholder of the example file gets fixed. For a field whose value equals the example, ask the user whether it stays.
- A value that only becomes available in a later step is not counted as something to fix before that step.
- Do not delete a field. Leave an empty list as `[]` and an empty ID as `""`. Some tools refill a deleted field with the example value.

## Verify with real input

Whether the settings to register classify real input correctly is checked with the replay of real input (section 6 of `references/long-run.md`).

- Collect at least 50 samples and save them at once to a file outside the repository copy. Inside the copy they would go out mixed into the change. Mask identifiers when quoting. With fewer collected, proceed with what there is and state the sample count.
- When replaying, call only the reading functions of the real code, not the writing ones.
- Save with each sample the information that arrives with the input in production (the mark that the sender is automated). Without it every automated notification is classified as written by a person, and false failures follow.
- Pass criteria look like this. The loading code exits 0, the existing targets are still in the list, and no key collides. Every sample of a known type is recognized, and 0 automated notifications are classified as written by a person. Repeats of the same event are grouped into one, and different types are not mixed. For a field that falls back to another target's value when empty, the resolved value is the new target's.
- Open the change request only after every required gate passed. If a gate is 「보류」, write the condition for verifying again in the body of the change request.
- After merging the latest main branch, run the loading gate again on the final state: main may have changed after the verification. If review changes the settings, run all gates again.
- Look at the diff before opening the change request. If a file that must not be touched changed, or raw sample text got in, stop.
- Do not delete the samples before the merge is confirmed. They are needed for re-verification after review.

## After it is applied

- Merged is not deployed. While the old version is still running, a new field can be ignored without a word.
- Some systems fail to reload the settings and keep running quietly on the old ones. Check the log line that says how many entries were loaded, and follow the first real item all the way through.
- To roll back, make a change that takes the name out of the list; do not delete the file. The rollback change passes the same gates.

## At the end

- Read `status` once more and show the step table.
- Uninstall or reset only when the user says so. Say what will be deleted and back up the settings first.
- When an automated send fails, do not send from the user's account instead. A message to other people would go out under the user's name.
