# Moving conditions from comments into tests

Comments are not forbidden. The work a comment did moves into a test, a type or a name, and the machine is given one thing only: a ceiling that keeps the number of comments per file from growing. A comment that states a reason the code cannot tell stays. The goal is not 0, and neither the plan nor a PR says "comments are forbidden".

## Verdict per comment

Read the comments one by one and handle each in one of these ways. When in doubt, keep it.

| Class | Handling |
|---|---|
| `코드를 다시 말함` (restates the code) | delete. First find where the information still lives (code, a name, a type, the specification) and write that down. If it cannot be found, do not delete |
| `지켜야 할 조건` (a condition to keep: an order, a boundary value, 「이 값은 저 파일과 같아야 한다」, 「여기서 던지면 안 된다」) | break the condition. If an existing test fails, delete the comment and record 「기존 테스트가 지킴」 with the name of the test. If everything passes, add the protecting test first, see it fail when the condition is broken, then delete and record 「새 테스트가 지킴」. If no test can express it (a file that starts a server on import, something that needs an external system to reproduce), keep the comment |
| `코드로 알 수 없는 이유` (a reason the code cannot tell: how an external system behaves, a measurement with its date, how an incident went, the circumstances, a security reason) | keep. When the specification says the same, compare its sentence with the comment and, if it holds everything, shorten the comment to one line pointing at that section |
| `우회 사유` (the reason for a bypass, such as 「import 할 때 환경변수를 읽어서 목을 둔다」) | first change the code so the bypass is gone, then delete |
| `지금 동작과 다름` (differs from what the code does now) | delete. First rule out that the comment is right and the code is wrong (a bug) |

- How to break a condition and the result table: `references/break-tests.md`.
- In code where a broken condition gives a slightly wrong number without an error (amounts, allocation, deadlines, SQL predicates), break the condition before classing a comment as `코드를 다시 말함`.
- A comment classed as `코드를 다시 말함` is compared sentence by sentence for information that would be lost. Measured numbers, dates, the behavior of an external system and reasons such as "must not" in a single clause get misfiled here.
- A comment that can be deleted only after a rename or a move of code stays. A PR that deletes comments does not change the behavior of product code.
- Directives a tool reads (deprecation markers, directives of a type checker or a coverage tool) are not deleted.
- Files that have to stay byte-identical copies are not touched.
- No new comments are added. Editing a comment that was kept does not raise the count.

## The comments you kept, and the documents you cited

Looking only at deleted comments misses kept comments that differ from the code. In all four comment-cleanup PRs the review found wrong sentences in kept comments: a sentence pointing at code that does not exist, an old formula, a retention period written as 14 days that is 30 now. Reading does not catch these, so pull three things out of the kept comments and check each with grep.

- Numbers, periods, units: find the constant or expression that sets the value and see that it is equal.
- Names of functions, modules, files, types: `git grep -nw <name>` shows whether a definition exists.
- Sentences such as "X calls this" or "used only in Y": grep the callers and compare with the sentence. One sentence said a file that is not in the repository calls a function, and that function had no caller at all.

A document cited as the ground for deleting a comment is compared with the real value too. A comment was deleted because "the example environment file has the same explanation", and that file differed from the code: it gave a default of 1000 where the real one was 5000. Load the configuration module, print the real value and compare; if the document is wrong, fix it in the same PR. With a wrong document as the ground, only the wrong information is left once the comment is gone.

## Deleting section titles

When only the informative ones among sibling section titles are kept, a kept title now covers the next sections as well. A qualifier in the title (「순수」, 「~ 전용」, 「~ 한정」) then spans code it does not fit. In one PR the review pointed at 14 places; going over everything by the same standard, 99 had to be restored, and the confirming review found 19 more.

- For each kept title, read the code down to the next sibling title, deleted ones included, and see whether the qualifier fits all of it. If not, restore the title at the next boundary as one line.
- Where the boundary is a named top-level declaration and the qualifier does not carry over into it, deleting is fine.
- Restored titles are checked by the same standard.
- A separator line that carries a title is looked at one by one: does the title give information the code cannot? One title that meant "the individual functions are not exported on purpose" was restored as a one-line comment.

## A ceiling on the comment count

- Write the number of comments per file into a baseline file and fail when it grows. The mode is `ceiling` (`references/baseline.md`). Count comments with the tokenizer or parser of the language: a regular expression also counts comment markers inside strings. When the counting script prints each group as one `file:line` line, `scripts/baseline.py` can compare it.
- Count groups, not lines. Counted by line, one reason of four lines is 4, which pushes toward shortening reasons. Line comments that follow each other directly are one group; a blank line splits them. A comment trailing a line of code counts as one each. A block comment is one group.
- This ceiling, unlike other baselines, may be raised. When a reason the code cannot tell has to be written, raise that file's number to the present count and give the reason in the PR body. A file that is not in the baseline has a ceiling of 0, so a comment in a new file needs a new line in the baseline, and that line shows in the review diff.
- Keep the uncounted exceptions narrow. When the file-head directives a compiler reads were left uncounted, text could be carried in the attribute values of such a directive to get around the ceiling. Narrowing to attributes the compiler interprets still left attributes that could carry text, so the exception was removed. In TypeScript the only comments not counted are a one-line `@ts-expect-error` and `@ts-ignore`. Any other directive that is needed is not deleted: it goes into that file's ceiling.
- A doc comment directly followed by another doc comment is attached to no declaration. The ceiling sees only the number of groups and misses this shape. If it recurs in review, count it separately and freeze it with a baseline file, whatever the number of blank lines between the two: a first version that skipped the case with a blank line was escaped with one blank line.
- The ceiling cannot stop everything. Adding lines to a run of line comments leaves the group count the same, and text can go into a long string constant instead of a comment.
- Test files may be left out. In a sample of 30 test comments, 17 gave the reason for choosing a case or fake data, so little could be deleted.
- Add the ceiling after the structure and type work is done. Added earlier, the PRs before it keep editing the baseline file.

## What else has to stay in step

- **`file:line` references in documents.** Deleting a comment pulls every line below it up. Find the references, including a bare `:N` without a file name, ranges and comma-joined ones, fix them in the same commit, and check by script that the old line and the new line hold the same code. Many are wrong already: in seven PRs, between 1 of 51 and 20 of 34 references pointed at another line on the default branch, and in one design document 16 of 17. Fix such a reference to the line of the code its sentence describes and say so in the PR body.
- **Sentences that cite a comment as their ground**, such as "see the comment in …". Fix them when that comment is deleted.
- **Tests that read source by regular expression or syntax tree.** See that a deleted comment does not change their verdict.
- **Several PRs editing references in the same document line** conflict on rebase: a line-based merge treats edits to different references within one line as a conflict. Split the three versions into words, one per line, and merge with `git merge-file`. Split only at spaces, backticks and parentheses. With hyphens, commas and slashes as boundaries, `2026-11-19` changed to `2026-11-20` on one side and `2026-12-19` on the other merged into `2026-12-20`, which neither side wrote. After the merge, `git diff --word-diff` shows whether both sides' changes survived unmixed.

## How much goes away, and what is gained

The share that goes away depends on what the directory is.

- One backend repository went from 2,058 groups to 762. Per directory the drop ranged from the 40s to the 70s in percent.
- In another repository of about 30,000 groups, deleting separator lines took 2%; directories full of external contracts and measured grounds lost 12 to 13%; configuration and cache directories, full of comments restating values and names, lost 53%. Overall it was about 4%.
- Sample classes: one backend repository (191 groups) had 38% restating, 41% reasons the code cannot tell, 9% conditions, 5% bypass reasons, 7% descriptions of public functions. One Python repository (182 comments) had 69% reasons and 24% restating.

Two things were gained. Comments and documents that differed from the code were found and fixed (in all four PRs), and conditions that existed only in comments became tests (36 conditions that passed when broken got a test). Of 6 comment-cleanup PRs, 4 got further commits after review that strengthened tests or restored comments. Do not skip the review or replace it with the implementer's report.

Token savings are not put forward as the reason for this work. In a repository where deleting comments shrank the product code in scope by about 5% (some 20,000 tokens), 4 tasks were given to an agent 3 times each on the commit before and the commit after. The cost difference per task was between −3% and +0.5%, smaller than the spread between repetitions, and quality did not differ. One task read 0 to 4 files of the scope, so it saved a few thousand tokens, while the standard deviation of total input on the same commit reached 25% of the mean. In one implementation task, all three runs before the cleanup appended a line to an existing doc comment and none of the three after it added a comment; other tasks showed no difference, so this is not established.

## If asked to measure the token effect

It costs money: the measurement above came to about 21 dollars including grading. To see an effect, run each task more than 10 times, choose tasks that read many files of the cleaned scope, or measure after removing far more.

- Run without the measurer's global settings, plugins, external tool connections and subagents, and fix the model and the reasoning effort. If the settings change between before and after, the two cannot be compared. Check the isolation with one phrase that exists only in the global settings: ask the agent to list every instruction it was given, and if the phrase shows up, the run is not isolated.
- Unpack one commit into a new repository without history and run there. In the original repository the agent can read a "comment cleanup" commit message or branch name with `git log` and behave differently.
- Do not unpack with `git archive`. `export-subst` in `.gitattributes` writes commit information into files and `export-ignore` leaves files out.
- Input tokens are almost all cache reads. A total mixes expensive cache writes with cheap cache reads, so look at the two apart, and at the cost.
- Measure exploration as the byte total of all tool results. Counting only the bytes of the file-reading tool misses what was read through shell commands.
- Count a failed run as having spent the cost cap. Counted as 0, the overall cap does nothing when every run fails at once, as with an authentication error.
- Mark grading items that ask for a fact that existed only in a comment, and look at the score without them as well.

## What you hand over

- **The full table.** For every deleted comment: file, line, original text, class, and where the information still lives (or the name of the protecting test and the result of breaking). For every kept comment: file, line, the reason for keeping it. The reviewer judges all of them again with this table and pulls the deleted comments out of the diff to see that no deletion is missing from it.
- **The PR body** carries, placed in the six sections: the conclusion with the comment counts before and after, counts per class, comment counts per file, the conditions moved into tests (gist of the comment, protecting test, result of breaking), the comments kept (counts per reason and a typical example), the confirmation that behavior is the same (`references/same-behavior.md`), how to test. It points at no document the reviewer cannot open, and says whether line numbers refer to the default branch or the working branch.
- **Commits** separate adding tests from deleting comments.
- **Size.** Split by directory so one PR stays under a few hundred comment groups. The reviewer has to be able to judge every one again.
