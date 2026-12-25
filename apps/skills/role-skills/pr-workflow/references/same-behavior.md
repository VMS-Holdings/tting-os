# Proving "same behavior" by machine

Switching on a rule, moving a file, deleting comments and moving where environment variables are read are changes that claim not to change behavior. Passing tests do not stand in for that claim: compare build output or run results side by side. The PR body says what was compared, what differed, and why it differed.

Check out the default branch and the working branch into two temporary folders and compare those. The folder being worked in is left alone.

| What changed | What to compare |
|---|---|
| comments or separator lines deleted | the build output with comments stripped is identical everywhere |
| a file moved | the build output differs only in import path strings |
| where environment variables are read; the startup check | with each required key removed in turn, the entry point's exit code and output are the same |
| an import added or moved | the order in which modules load is the same for every entry point |
| values built at run time (tool descriptions, input schemas, guidance text) | their JSON dumps are identical byte for byte |
| lint configuration | in the configuration that really applies to each kind of file, nothing changed except the rules added |
| tests | nothing is gone from the list of tests, and what is new is only what this PR added |

## Comparing build output

- A build configuration that writes no output makes both folders empty and equal. Add the option that makes it emit.
- Without the option that strips comments, the output differs by the deleted comments. For TypeScript the whole command is in `references/tool-pitfalls.md`, "TypeScript and the build".
- Test files are not part of the build, so added tests do not show in the comparison. The output of the product code has to be identical. Build a sub-package separately with its own configuration.
- When code was split out into another file, the export list and the moved block differ as well. Write the extent of the difference into the PR body.
- Before comparing bundler output, find out whether a build tool scans the text of the source tree to produce output. In a repository whose tool builds CSS from words that look like class names, adding a CI workflow file created one CSS rule from the words in that file. Check what is scanned and exclude where needed.
- Write the number of output files compared into the PR body.

## Running the entry points

Remove each required key in turn, or set it to an empty string, run the built entry point, and compare exit code, stdout and stderr with the default branch. Include the case with every key empty and the case with the first and the last key removed together. This was run as 70 cases over 13 entry points, and as 118 over 14.

- The premise is: "when any required key is missing, the entry point does nothing and dies right after start with a non-zero code". The method is safe only under it. Run the all-empty case first; if it ends with 0, writes to stdout or does not finish within the time limit, do not run that entry point any further.
- Do not use this method in a repository that accepts an empty string as a value: the empty-string case becomes a normal start.
- Leave out keys the entry point does not check at startup. Without such a key the process may get as far as an external system. Do not run a normal start with every key filled either.
- Put changed error messages into a before-and-after table. Grep the repository for alerts or dashboards that rely on the wording, and write that places outside the repository were not checked.

## Order for moving where environment variables are read

1. Switch on the rule that blocks direct access and freeze the existing accesses as counts.
2. Check the required keys all at once in the first statement of each entry point. This guarantees "dies right after start" first.
3. Move the environment variables of the tests into fixed values in the test runner's configuration.
4. Move reads at module top level into the function that uses the value.

With 4 before 2, a batch that used to die at startup dies after running part of a migration or of its queries.

When the way of reading changes, line up three cases in a table: absent, empty string, has a value. A place that used the default only for an absent value, replaced by a helper that also uses the default for an empty string, behaves differently on the empty string.

## Adding or moving an import

One added import is enough to change behavior when it makes a module with top-level side effects load earlier. In the build output, follow the top-level imports from each entry point and compare the load order with the default branch. A change from a dynamic to a static import was dropped after the load order turned out different in 5 entry points.

Moving a file silently breaks tests that mock a module by a path written as a string. When the path no longer matches the real module, no error appears and the mock is not applied. After the move, see that the call-record assertions of those tests pass. Tests keyed by a source path, paths written in documents and paths in the baseline file change with it.

## Once in a test environment

For a PR that can change behavior at run time, suggest to the user that it is run for real in a test environment after the merge, to see that the result (row counts, logs) is the same as before. Which environment and what to run is the user's decision. A PR that moved where environment variables are read, run in a test environment, turned up an existing defect: every run failed in the load stage after receiving an upload, although unit tests, the build comparison and the review had all passed. Write that branches the run did not take were not checked.

Existing defects outside the scope turn up during this work. One that misleads users or loses data goes into the plan as a separate PR. Something like an order dependence between tests is noted in the PR body.
