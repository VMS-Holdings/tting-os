# Recurring mistakes into checks

When the same mistake keeps coming back, do not add a line to the rules document. Change the structure and the types so the mistake cannot be made; where that does not work, block it with lint and tests; and have local and CI run those checks with the same command. The numbers in these files were measured while applying this to a few TypeScript and Python repositories.

## Inputs

- The repository and its rule documents (`CLAUDE.md`, `AGENTS.md`, a review guide). Where the repository's rules differ from this text, the repository's rules win.
- A way to read the review history (`gh`). A repository without reviews written by people is counted from the substitute material in `references/survey.md`.
- The CI configuration and the list of required checks. Without permission to query the list, ask the user to confirm it.

Decisions that belong to the user are listed in `SKILL.md`. Changes of behavior or policy are grouped under 「정해야 하는 것」 (to be decided), each option with what it blocks, what it delays and which specification document changes.

## Order

1. **Count the review history first.** Count the review findings of about the 40 most recently merged PRs and the `fix` and `revert` commits of the last 90 days, in the same classes. Do not start by moving the rules written in the rules document into lint. In one repository the rules of the document had 0 findings, and what recurred was 「주석과 문서가 동작과 다름」, 「판정 로직 오류」, 「조회 실패를 정상값으로 보임」, 「새 항목을 등록 목록에 안 넣음」. No code is changed in this step. Commands and what is easy to miscount: `references/survey.md`.
2. **For each class, write the mechanism and ask whether it would really have stopped the mistake.** The mechanisms are structure, type, lint, a test that reads source (`소스를 읽는 테스트`: it parses the source and looks for a forbidden shape) and a registry test (`등록 목록 테스트`: it checks that every item in the code is also in a document or a list). Take the past PRs that fixed the mistake one by one and ask: had this mechanism existed, would it have stopped this one? In one repository, of 5 PRs that fixed a missing retry on an external call, none was fully stopped by structure and lint. Structure stopped only some causes, such as "did not go through the retry function"; a wrong choice of which errors to retry stayed the same with every helper in one place, and what stopped it was a change of policy. A class no machine can stop, such as wrong decision logic, goes under 「막지 못하는 것」.
3. **Show the one-page survey and settle how far to go.** What to weigh: the size of the code, the number of contributors, whether mistakes recur, whether anything is deployed. For a small repository with one author, do stage 1 of step 4 and the lint for written-only rules first, and offer the last stage (comments into tests) as optional. A written-only rule that was never flagged in review is moved into lint only when it is cheap: rules with 0 violations, switched on together in one PR.
4. **Block in this order.** Each stage is the premise of the next.
   1. Local and CI check the same scope with the same command. Only then do the checks added later give the same result on both sides, and only then can a baseline file be trusted. `references/ci-parity.md`
   2. For each recurring mistake, first build the structure in which it cannot be made, move the call sites, then block the way around it with lint. A lint that says "external calls go through this function" can name the replacement only when the function exists. What lint cannot express goes into a test that reads source; forgetting to add an item to a list goes into a registry test. `references/tool-pitfalls.md`
   3. Tighten types and directory boundaries. Existing violations are not fixed in one go: freeze them as per-file counts so that an increase fails. `references/baseline.md`
   4. Move conditions that are written only in comments into tests. This comes last because a comment that explains a bypass can be deleted only after stages 2 and 3 removed its cause. `references/comments-to-tests.md`
5. **One PR does one thing.** Do not mix moving code, switching on a rule, deleting comments and changing policy. Only then can "the behavior is the same" be verified by machine, and the reviewer has one changed behavior to weigh.
6. **Break every added check to see that it catches.** Break the condition the check claims to protect, on purpose, and watch it fail; with several conditions, break them one at a time. Detection power is measured with errors planted by a reviewer who took no part in the implementation, not with the implementer's own. `references/break-tests.md`
7. **A PR that claims no behavior change proves "same behavior" by machine.** Not with passing tests: compare build output or run results side by side. `references/same-behavior.md`
8. **Measure the effect.** When the merges are done, count the reviews of the same number of PRs again in the same classes and see whether the findings of the targeted classes went down.

## When building a check

- **The failure message says how to fix it.** A lint message names what to use instead; a failing test prints the `file:line` it hit and what to do. An agent reads the message and fixes from it, so the message is the instruction.
- **The same sentence in the rules document and the review guide, and a test that they are equal.** Compare line by line. A substring comparison still passes when the document drops the last clause or appends other words.
- **A rule in the document names what to use and which check fails when it is broken.** No rule exists as a sentence without a check. Write down the shapes the check cannot catch as well, and run those shapes through the check to see that the stated limit is true.
- **No lint that catches a narrow shape.** A lint that forbids a hand-written retry loop is escaped by renaming.
- **A rule that is only right together with another option is not switched on alone.** `references/tool-pitfalls.md` has a case where code fixed as the rule asked dies at run time.
- **One decision implemented in two places that drift apart** is blocked by a test that imports the constants and the decision of both sides and compares them. Writing the value again in the test makes a third copy.
- **A registry test fills its gaps in the same PR.** Items found missing when the test is first added are added there. One repository had 16 keys missing from the example environment file.
- **Reducing existing violations is not a goal.** Only keep them from growing.

## Shape of what you hand over

The one-page survey of a repository you counted has these six parts.

1. 「되풀이된 실수」 (recurring mistakes): a table with the columns `분류`, `건수`, `PR`, `막을 수단`, `막지 못하는 것`
2. 「글로만 있는 규칙」 (rules that exist only as text): a table with the columns `규칙`, `검사`, `지적 수`
3. 「로컬과 CI 의 차이」 (local versus CI): commands, scope, whether the check is required
4. 「기존 위반」 (existing violations): the number of bypass marks, and for each rule to be switched on the number it flags today
5. 「주석」 (comments): the number of comments and the classes of the sample
6. 「효과 측정」 (measuring the effect): how many PRs will be counted again, the class names with an example of each judgment

After the survey, show the work stage by stage in five columns: `제목`, `지금 걸리는 수`, `할 일`, `정해야 하는 것`, `막지 못하는 것`. Issues are created only after the user agrees.

When the user brings counts of their own and asks whether a proposal holds or for a plan, work from their counts. The answer is the verdict with its reason, then the steps in order, each with why it comes at that place. Their material is not copied back into the six parts; a part goes in only for what is still to be counted.

The PR body follows "One shape for PR bodies" in `SKILL.md`; open `references/pr-body.md` when writing it.

Break results go into the table of `references/break-tests.md`.
