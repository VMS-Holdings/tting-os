# The team glossary: check a text, record a correction, start one

A glossary is a table of what a team decided to call things. People read and write the table. The script reads the same table as its rules and finds what is left in a text, so the document and the check cannot drift apart. It holds names, abbreviations and spellings: lists that have an end. What does not go in is decided in `SKILL.md` under "Where a correction is recorded".

## Inputs

- The path of the glossary file. It lives with the team's texts, not in this skill's folder: one skill can serve several teams only when each glossary is outside it. If the user did not name it, look in the working folder for a file that has the header `쓰지 않는 말`. If none is found, ask.
- The text to check: files, or text passed on standard input.
- For recording a correction: the remark in its original wording. Which word in which text is to be replaced by what.

## The four tables

A glossary is split into sections by topic, and a section holds only the tables it needs. The script recognizes a table by its header row, so the header words are fixed (spaces inside a header cell may differ).

| Table | Header cells | Holds | Script |
|---|---|---|---|
| Word table (`낱말 표`) | `쓰는 말`, `쓰지 않는 말`, `메모` | Words and fixed phrases that are not used in any context | Searched |
| Pattern table (`패턴 표`) | `쓰는 말`, `쓰지 않는 패턴`, `이름`, `메모` | What cannot be listed as words: a number is attached, the combinations are many, or the letters have to be caught except inside another word | Searched as a regex |
| Context table (`문맥 표`) | `이럴 때`, `쓰는 말`, `쓰지 않는 말` | Words that are right in one context and wrong in another | Not searched |
| Test table (`시험 표`) | `이름`, `걸려야 할 문장`, `지나가야 할 문장` | Sentence pairs that show a rule catches only what it should | Run by `test` |

`쓰는 말` is the term to use, `쓰지 않는 말` the banned term, `이럴 때` the context, `걸려야 할 문장` a sentence that has to be caught, `지나가야 할 문장` a sentence that has to pass.

```
| 쓰는 말 | 쓰지 않는 말 | 메모 |
| --- | --- | --- |
| 예약 판매 | 예판 | 팀 안에서만 통하는 줄임말이다 |

| 쓰는 말 | 쓰지 않는 패턴 | 이름 | 메모 |
| --- | --- | --- | --- |
| 장바구니 | `카트(?!리지)` | 장바구니를 뜻하는 카트 | 「잉크 카트리지」는 잡지 않는다 |

| 이럴 때 | 쓰는 말 | 쓰지 않는 말 |
| --- | --- | --- |
| 정기 구독을 끝내는 것을 말할 때 | 해지 | 탈퇴 (계정을 없애는 것은 탈퇴로 쓴다) |

| 이름 | 걸려야 할 문장 | 지나가야 할 문장 |
| --- | --- | --- |
| 장바구니를 뜻하는 카트 | 카트에 담은 책은 30일 동안 보관해요 | 프린터 카트리지는 문구 코너에 있어요 |
```

### How the script reads a cell

Use these rules to write a row, and to read the tables by hand when the script cannot be run.

Word table:

- `쓰는 말` and `쓰지 않는 말` hold terms separated by commas, nothing else. Examples, exceptions and reasons go into `메모`. A comma between digits (`3,000원`) is not a separator.
- The search ignores spaces and letter case. `예판` also catches `예 판`, so the spaced form is not listed separately. For the same reason letters that span two words are caught: `예판` hits 「아래 예 판매가」. A term for which such sentences really occur moves to the pattern table, which matches spaces as written.
- Letters inside a `쓰는 말` term of the same row are not caught. With `쓰는 말` = `프로모션`, a ban on `프로모` lets `프로모션` pass. If a name that contains the banned term has to be written as it is, add that name to `쓰는 말` of the same row.
- A `쓰는 말` term protects only its spacing as written. So `쓰는 말` = `전자책` with `쓰지 않는 말` = `전자 책` catches the spaced form only.
- A word that conjugates is listed once per stem form: `입고시키`, `입고시켜`, `입고시켰`.
- A term that starts or ends with a Latin letter or a digit is not caught when a Latin letter, digit or underscore is attached to it: `POD` does not hit `podcast`. Hangul has no such boundary: `카트` hits `카트리지`.

Pattern table:

- The regex is wrapped in backticks, and a `|` inside it is written `\|`. The syntax is Python `re`, case-insensitive. Wrap a part that has to match case in `(?-i:...)`.
- `이름` is what is printed on a hit. The test table refers to a pattern by this name, so it is unique.
- Korean particles attach to the word. Closing the right side with `(?![가-힣])` misses 「카트에」. List only the letters that may not follow: `카트(?!리지)`. To leave out words with letters attached in front, use `(?<![가-힣])`.
- A pattern row always comes with its sentence pair in the test table.

Context table:

- The script does not search it. The writer reads `이럴 때` and chooses. Words used in everyday sentences belong here; in the word table they would catch sound text. The context in which the word is fine is written in parentheses after `쓰지 않는 말`.

Test table:

- `이름` is one banned term of a word table, or the `이름` of a pattern row.
- `걸려야 할 문장` has to be caught under that name. `지나가야 할 문장` may not be caught by any rule. When there is only one of the two, the other cell holds `-`.
- Pick `지나가야 할 문장` from: another word that contains the same letters, the same word used in another sense, the sentence rewritten with the term to use.

Dates, the person who made the remark and how it came up are not written into the glossary. They go into the change record (commit message or PR body).

## Check a text

Before writing a new text, read the glossary: the script does not find context-table words, so they are chosen while writing.

```bash
python3 scripts/term_check.py check <glossary> <text file>...
```

A `-` in place of a file reads standard input. The script needs Python 3.9 or later.

```
notice.md:4: [예판] 「예 판」 → 예약 판매 · 팀 안에서만 통하는 줄임말이다
notice.md:4: [천 원으로 줄인 금액] 「3천원」 → 3,000원 · 금액은 숫자로 끝까지 적는다
걸린 곳 2건 (낱말 15개, 패턴 3개로 점검)
```

Each line gives file and line number, the name of the rule, the text that was caught, the term to use, and the memo. Exit codes: 0 nothing caught, 1 something caught, 2 usage, file or glossary error.

- Fix until the output says `걸린 곳 0건`, then send the text. The word and pattern tables hold only what is banned in every context, so a hit is a place to fix. A rule is printed once per line even when the line holds the term twice, so run the check again after fixing. The only hits that may stay are the false positives below, and every line left is listed in the report.
- The script skips code blocks, quote lines that start with `>`, backtick spans and URLs. In a `.html` file it also skips tags and what is inside `<code>`, `<pre>`, `<style>`, `<script>`. It does read inside double quotes.
- Some places need the banned term as it is: a code identifier, and a quotation of what someone said or wrote. Do not reword those. Put what a person said or wrote on a `>` quote line, and wrap a code identifier or a screen name in backticks.
- The context table is checked by you. When the text holds a `쓰지 않는 말` of a context table, read whether that place is the `이럴 때` of the row, and decide.
- A sound sentence that was caught is a false positive. Do not bend the text to pass. The rule is too wide: fix the glossary by step 4 of the next section. If that cannot be done now, leave the line as it is and list it under `규칙을 고칠 곳`.
- Exit code 2 with `읽지 않은 표가 있다` or `규칙을 하나도 읽지 못했다` means a header of the glossary is off. The script stopped so that a text does not pass with 0 hits while rules are missing. Fix the header and run again. A table whose column names were all changed is not recognized at all and is skipped without a message, so also compare the word and pattern counts at the end of the output with the glossary.
- The glossary itself is skipped. Other documents that cite banned terms as examples, such as style rules or agent instructions, have to wrap those examples in backticks, or they are caught.

## Record a correction

This is for remarks like 「이 말 쓰지 마」 or 「이건 이렇게 불러」. First find the expression in the whole of the present document and fix it there. Then put it into the glossary so that the next text keeps it. Word replacements collected from a person's edits of an agent's draft go through the same five steps.

### 1. Pick the table

A remark that is not about a name, an abbreviation or a spelling does not go into the glossary at all. For the ones that do:

| The remark | Table |
|---|---|
| Replace a word or a fixed phrase by another (「카트 말고 장바구니」) | Word table of the section for that topic |
| The same, with a number attached or many combinations (「3천원」, 「5천원」) | Pattern table of the same section |
| A word that is right in one context and wrong in another (`해지` only for ending a subscription) | Context table of the same section |

A word enters the word table or the pattern table only when it is wrong in every context. A word that everyday sentences use too, like 「취소」 or 「확인」, would make the check stop sound text. It goes to the context table.

### 2. Look for rows that overlap

Search the glossary for both the word in the remark and its replacement.

- The same term is already there: change that row. Do not add a second one.
- The remark runs against an existing row: show the two rows side by side and ask the user which one stays. With both in the glossary, either word gets caught.
- `쓰는 말` holds a word the team really uses. When the remark names no replacement, or you doubt that the team uses that word, look it up in texts and conversations of the team. Do not coin a word.

### 3. Write the row

Write it by the cell rules above.

### 4. Test

For every row added to a word or pattern table, pass three sentences: one with the banned term, one rewritten with the term to use, and one sound sentence that contains the same letters as the banned term. Only the first line (`stdin:1`) may be caught. The third sentence is the test for false positives: after a ban on `카트`, use a sentence with `카트리지`. Because the word table ignores spaces, also pass a sentence where the letters span two words when the term has only two or three letters: a ban on `예판` hits the 「예 판」 in 「아래 예 판매가」.

```bash
printf '%s\n' "카트에 담은 책이에요" "장바구니에 담은 책이에요" "프린터 카트리지는 문구 코너에 있어요" \
  | python3 scripts/term_check.py check <glossary> -
```

When a sound sentence is caught, fix the row with whichever fits:

- Write the banned term longer.
- If a name that contains it has to be written as it is, add that name to `쓰는 말` of the same row. This works in the word table only. A pattern row catches the name even when it is listed in `쓰는 말`, so shut it out in the regex.
- Move the row to the pattern table and shut out the letters that may not follow (`카트(?!리지)`). A hit across two words also goes away there, because the pattern table matches spaces as written.
- If everyday sentences use the word, move it to the context table.

Pattern rows, and rows that were fixed because of a false positive, keep their sentences in the test table. That stops the same false positive from coming back when the rule is edited later.

```bash
python3 scripts/term_check.py test <glossary>
```

`test` runs every sentence of the test tables. It also fails on a banned term that is listed in two rows, on a `쓰는 말` of any table that another row's rule catches, and on a table it did not read because of its header. Pattern rows that lack test sentences are listed under `살펴볼 것`. Fix until it prints `결과: 통과` (exit code 0). With failures it prints `결과: 실패` and exits with 1.

If another document cites banned terms as examples, run `check` on it as well. The new term may be among its examples.

### 5. Put it up

Show the rows to the user first. If the glossary is in a repository, use that repository's change procedure (branch and PR); if not, edit the file. The change record says in one or two lines who pointed out what in which text, one line per remark when there are several.

## Start a glossary

1. Copy `references/glossary-template.md` to the place the user names. Ask when it is unknown.
2. Delete the example rows and fill the tables with the words the team really uses. Take them from the remarks and rules the user gave and from texts the team already wrote. Do not fill it with words that are not there. As the template's first paragraph says, delete that paragraph and the 「(예시)」 in the section titles, and keep its section 「표 쓰는 법」 for the people who will edit the glossary.
3. Pick the table for every row by step 1 above and run `test`.

## Run the check automatically

A hook can run `check` right before every call that sends text out: writing a document file, a PR or issue body, sending through a messenger or a document tool. The shape of a hook depends on the tool, so build it the way that tool does, and hold to these:

- For a call that edits, pass only the text that goes in. If the text being removed is passed too, the call that fixes a banned term is the one that gets blocked.
- Do not pass the glossary, rule documents that cite banned terms as examples, or agent instruction files.
- Write HTML into a temporary file that ends in `.html` and pass that. Text on standard input is not treated as HTML, so tags and code would be caught.
- When the hook blocks, show the output of `check` as it is, and say that a code identifier goes in backticks and an original quotation on a `>` line. Without that way out, quotations that should stay get reworded.
- Context-table words are not caught by `check`. To hold those too, add a second hook that blocks writing calls when the glossary was not read in this session.

## Shape of the result

After checking a text:

```
용어집: docs/glossary.md (낱말 15개, 패턴 3개로 점검)
걸린 곳: 5건, 고친 뒤 1건
감싼 곳: 고객 문의를 옮긴 줄의 「카트」는 고치지 않고 `>` 인용으로 두었다
문맥 표로 고친 곳: 셋째 문단의 「탈퇴」를 「해지」로 (정기 구독을 끝내는 이야기다)
규칙을 고칠 곳: 남은 1건은 오탐이다. 12줄의 「프린터 카트리지」가 [카트] 에 걸린다
```

Labels: `용어집` glossary and the counts it was checked with, `걸린 곳` hits before and after fixing, `감싼 곳` places wrapped instead of reworded, `문맥 표로 고친 곳` places fixed by the context table, `규칙을 고칠 곳` rules to fix because of a false positive.

After recording a correction:

```
넣은 곳: 「주문과 결제」 절의 패턴 표
줄: | 장바구니 | `카트(?!리지)` | 장바구니를 뜻하는 카트 | 「잉크 카트리지」는 잡지 않는다 |
시험: 문장 셋 가운데 첫 줄만 걸림, test 결과 통과
넣지 않은 것: 「~함」으로 끝내지 말라는 지적은 문체라 용어집 밖이다
물을 것: 「바스켓」으로 쓰자는 지적이 「장바구니」를 쓰라는 줄과 반대다
변경 기록에 적을 것: 누가 어떤 글에서 무엇을 지적했는지
```

Labels: `넣은 곳` section and table, `줄` the row, `시험` test result, `넣지 않은 것` remarks left out and why, `물을 것` what the user has to decide, `변경 기록에 적을 것` what goes into the change record. When a text was fixed, its full text stands above the report.
