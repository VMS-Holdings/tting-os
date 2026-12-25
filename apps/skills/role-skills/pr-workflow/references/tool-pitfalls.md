# Pitfalls when building a check, by tool

Read only the section of the tool the repository uses. An item that names a version was confirmed on that version; confirm it again on another.

## Tests that read source, and registry tests

What lint cannot block goes into a test that reads source: whether a write site appeared outside the designated module, whether every key the code reads is in the example file, whether a write tool is listed in its section of the document.

- **A case the test cannot decide fails.** If the target of a write statement cannot be resolved even after following constants and arguments, do not let it pass: say which file and what, and fail.
- **A check that collects keys is escaped by a wrapper that passes the key as a variable.** Such a wrapper did appear. Also compare the total number of calls to the read helper with the number of calls whose first argument is a string literal.
- **When a document is cut at section titles to find items inside, remove code blocks before cutting.** A line starting with `# ` inside a code block is read as a title.
- **When comparing the files the runner runs with the files on disk, build the disk list by walking the folder.** `git ls-files` leaves out new files that are not tracked yet.
- **Shapes the check cannot catch** are pinned as a test named 「알려진 한계」 (known limit) or written into the PR body.
- **A literal NUL byte in a source file** makes `git grep`, `git diff` and the diff view of the code host treat the file as binary; the reviewer of a PR that edited such a file could not see the diff. Have it written as an escape, and keep a test that fails with the `file:line` when a tracked text file holds a NUL.

## ESLint

- **The same rule name in several blocks silently drops the earlier prohibition.** In flat config, when several blocks match one file and use the same rule name, the options of the later block replace those of the earlier one whole. A boundary rule put into two blocks as `no-restricted-imports` missed 4 of 8 crossing imports. Take the core rule out of `builtinRules` in `eslint/use-at-your-own-risk` and register it again under a different name for each use.
- **After adding a rule or changing a block**, print `eslint --print-config <file>` for a product file, a test file and an exception file and compare with before. Nothing but the added rule may differ.
- **The built-in freezing of existing violations** exists in flat config from 9.24. `--suppress-all` is used once, at the start: used later, it takes new violations into the baseline. For one newly enabled rule use `--suppress-rule <rule>`. Only errors are counted, so enable rules as error. When the count goes down, it fails with exit code 2. `--pass-on-unpruned-suppressions` removes that failure, so keep it out of the lint command. ESLint writes this baseline file without a final newline.
- **`--prune-suppressions` runs only after a check.** Run alone, it lowers the frozen count of a file that shrank even while another file has grown. In 10.15.0, a syntax error in one frozen file made the file unparsable, its violations counted as 0, and its whole entry was deleted. Run prune only after `eslint <scope> --pass-on-unpruned-suppressions` passed; then the entry stays.
- **Switch on `linterOptions.noInlineConfig: true` with it.** Otherwise a frozen baseline is escaped with one comment line. In a repository that cannot switch it on, test that "no directive comment disables a rule", and extract the comments with a parser. A line-based regular expression misses configuration comments (`/* eslint <rule>: off */`), rule lists that span lines and two block comments on one line, and it wrongly flags characters inside strings and rule names mentioned in the reason text after `--`.
- **Counting from JSON output**: counting only `messages` leaves out violations that are already frozen or disabled inline (`suppressedMessages`).
- **Rules that use type information** work only when the dependencies of sub-packages are installed. Without them that code is typed as `any`; once 662 new violations appeared. Put the install step into the lint job of CI as well.
- **`no-unnecessary-condition`** with `noUncheckedIndexedAccess` off flags the `undefined` check on a value read from a `Record` by index as unnecessary. Deleted as told, the code throws a TypeError at run time. Switch the rule on together with that compiler option.
- **`projectService`** finds only the nearest `tsconfig.json` of each file. When test files belong to a separate tsconfig this gives parse errors; use `parserOptions.project` there.
- **`@typescript-eslint/ban-ts-comment`** by default allows `@ts-expect-error` with a description (confirmed on 8.72.2 and 8.73.0). To block it with a description too, pass `'ts-expect-error': true`.
- **Moving from 8 to 10**: `@typescript-eslint/semi` is gone, `no-extra-semi` and `no-mixed-spaces-and-tabs` left the recommended set, and the default of `no-constant-condition` got looser. Take the results to compare before and after from `eslint -f json`.
- **`preserve-caught-error`**, in the recommended set of 10, asks to pass the caught error on as `cause`. A repository that drops the original error on purpose, so that an `Authorization` header stays out of the log, keeps this rule off and writes down that it can be switched on only once there is a way to pass on the error without the header.
- **A regular expression inside a `no-restricted-syntax` selector ends at `/`.** Write `/` as `\x2F`.
- **`no-irregular-whitespace` does not catch a NUL byte.**
- **`npx` with a tool that is not installed in the repository** tries to download it from the registry. Call the installed executable directly, or use `npx --no`.

## TypeScript and the build

- **`X.ts` and `X.tsx` in the same folder**: tsc leaves the `.tsx` out of its file list. If another file imports that `.tsx` it is still checked, but nobody imports a test file, so it drops out of the check. The test runner runs both, so nothing shows. In one repository tsc read 737 test files and the runner ran 740. Rename the `.tsx` and keep a test that fails when the same name appears again.
- **The Next.js build discards type diagnostics of test files.** Run `tsc --noEmit` separately. If types are generated, have them generated first so local and CI read the same files.
- **The command for comparing build output** is `tsc -p <tsconfig> --removeComments --sourceMap false --declaration false --outDir <temp dir>`. When the tsconfig has `noEmit: true`, add `--noEmit false`.
- **Tailwind v4** scans the files of the source tree and builds CSS from words that look like class names. Exclude paths that should not be scanned with `@source not`.
- **A "value may be missing" error (`noUncheckedIndexedAccess`)** is not silenced with `?? 0`, `?.` or `!`. `!` and unnecessary assertions can be blocked by lint rules; `??` and `?.` are stopped only by the failure message and by review.
- **A strict option that cannot go into the main configuration yet** runs from a separate configuration that adds only that option, with its count frozen. Deduplicate errors by (file, line, column, length, code): one file in several projects is counted once, and the length is there because two index accesses inside one expression share the start position and the code. When the baseline reaches 0, move the option into the main configuration.

## vitest

- **`unstubEnvs: true`** puts values set with `vi.stubEnv` back before each test starts. Values set at file top level, in `vi.hoisted`, in `beforeAll` or in the body of a `describe` are gone before the first test, so block those four positions with lint.
- **`process.env.X = process.env.X || 'test'` at the top of a test file** runs with the shell's value when the shell has one. Put fixed values into `test.env` of the runner configuration. In one repository 7 tests failed once fake values were set in the shell. Give addresses a `.test` name that does not resolve, so that a forgotten mock still sends no real request.
- **The list of files the runner runs** comes from `vitest list --filesOnly`.

## npm and bun

- **A lock file made with npm 11 failed `npm ci` on npm 10** (27 missing packages). Make the lock file with the version CI has and see that `npm ci` works in an empty environment.
- **Scripts run with bun, tests run on Node**: put the paths of both bun and node into the PATH of the empty environment. With bun alone, bun puts itself in place of `node` and the tests run on the bun runtime. In that state 2 suites failed, and over repeated runs those suites were sometimes reported with 0 tests and exit code 0, which looks like a passing check. Install both runtimes in CI too.
- **`~/.npmrc` pointing at a private registry proxy**: the package manager can rewrite package addresses in the lock file to the proxy. bun 1.3.14 tried to fetch from the address in `~/.npmrc` although `bunfig.toml` named the official registry, and fetched from the official registry once the repository had its own `.npmrc`. A repository that has to use the official registry keeps an `.npmrc` in the repository, and before a PR the lock file is grepped for the proxy host.

## Python (ruff, mypy, pytest)

The same approach was applied to one Python repository through merge and deployment.

- One check script runs `ruff check`, `ruff format --check`, `mypy` and `pytest -q`, and CI calls that script.
- Only rules with 0 existing violations, or whose violations could be fixed in the same PR, were switched on, so there was no baseline file. The 93 errors of mypy strict were fixed in the same PR without `# type: ignore` and without `cast`.
- Switch on the rules that block bypasses: `PGH003`, `PGH004`, `RUF100`. An API to forbid goes into `TID251` (banned-api) together with what to use instead.
- Third-party packages without type information are exempted by listing module names one by one, not switched off globally. A strict item is also switched off only in the single module that needs it.
- A structural rule lint cannot express is blocked by a pytest test that reads the source with `ast`, and its failure sentence names what to use instead.
- Count comments with `tokenize`. The comments that disable a check (`# noqa`, `# type: ignore`) were counted with them and put under the ceiling.
