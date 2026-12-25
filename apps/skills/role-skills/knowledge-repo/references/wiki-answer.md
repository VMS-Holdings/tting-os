# Wiki: answer a question

Build the answer from curated pages. Open raw sources only to confirm where a statement came from: an answer rebuilt from raw sources skips the links and the disagreement marks that the curated pages carry.

## Steps

1. Read the index (`index.md`). Every question starts there. Pick candidate pages from the one-line summaries. Pages written in Korean still spell code identifiers and English abbreviations as they are, so match on the question's wording and on any identifier or abbreviation in it.
2. Open the candidates. Build each path from a name that is in the index and the section it sits under: `[[refund-window]]` under `## policy` is `wiki/policy/refund-window.md`. Under a subsection, the type section above it names the folder. Do not open a path you guessed.
3. Follow the links inside the page. An answer usually spans several pages: a policy links to the decision behind it and to related procedures. Look each linked name up in the index and open it the same way. In `[[name|shown text]]` the name is the part before `|`.
4. Open the raw sources behind the pages you used (see "Sources").
5. Look for disagreement marks in the frontmatter of those pages (see "Disagreements").
6. Write the answer (see "Shape of the answer").

No candidate in the index: before you say the wiki does not have it, search the curated-page folder once for the question's words, if you can search files. A page can be missing from the index.

Open the change log (`log.md`) only for questions about time, such as what changed recently or when something was added. It is a large file; the newest entries are at its end, so read the end. Open the older history split off under `log/` only when the question points at that period.

## Sources

The `sources` key of a curated page lists raw-source files, not links. The link a reader can open is `source_url` in the frontmatter of that raw file. So open the file and read its `source_url` before you give an answer with a source.

- An answer built from several pages needs the raw source of each piece. A `^[raw/…]` marker at the end of a paragraph names the raw source that paragraph came from.
- "Found in the wiki, raw source not opened yet" is not an answer. Open it now and finish.
- `source_url` empty, or the file named in `sources` missing: do not make up a link. Give the content as it is, and where that source's link would go write 「원본 링크가 기록돼 있지 않다」.
- If this wiki's rules put links directly in `sources`, that link is the source.

## Disagreements

When a page you rely on has `contested: true` or a `contradictions` list, do not answer as if one side were settled. Open the pages named in `contradictions` too, give each position with its own date and source, and say that the point is not decided yet. Nothing under a page's 「확인하지 못한 것」 (unverified) section is passed on as a confirmed fact.

## Three cases

Split the question into its parts and sort each part separately.

| The part is | Answer |
|---|---|
| in the wiki | Follow the steps above and end with the sources |
| not in the wiki, but answerable from general knowledge | Say first that the wiki does not cover it and that this part is general knowledge, then answer. Do not word it like a policy or decision of the team |
| not in the wiki, and a fact only the team knows | Say the wiki does not have it, so you cannot answer |

A thin or vague page is reported as thin or vague. The gap is not filled with a guess.

Where the wiki leaves a part open (not covered, undecided, or with something still to be settled), end that part with how the reader can close it: the originals the wiki copied from, which may have changed since, and whom to ask, from the rule file or else by role (the people in that discussion, whoever owns that area). A page that says something is still to be settled may be behind: give the day it was last changed.

## Words kept out of the answer

`index.md`, page file names, `[[name]]`, `wiki/…` and `raw/…` paths, and frontmatter key names are for finding the answer. They appear neither in the answer nor in its source list: not 「`[[refund-window]]` 문서에 따르면」, not 「`wiki/policy/…` 를 보면」. The reader does not need to know how the wiki is laid out, and the only link they get is the origin link. Put a disagreement mark into words (「아직 정해지지 않았다」) instead of naming the key.

Exception: answer with paths when the question is where a document is, or when the reader is about to edit the wiki.

## Shape of the answer

Give the conclusion first, in one paragraph. Add scope, exceptions or steps only as far as the question needs them.

| Question about | Include |
|---|---|
| a policy | the rule, where it applies, the key rules and exceptions |
| a decision | what was decided and why, the alternatives that were considered |
| a procedure | numbered steps, how to verify the result, how to undo it |
| a term | a definition in one or two sentences, what the team means by it |

End with 「출처」 (sources), listing only links that you read in raw sources opened in step 4. An answer on a contested point looks like this:

```
환불 기한은 아직 한 가지로 정해지지 않았어요.
- 환불 안내 문서(2026-03-02)에는 결제 후 7일로 적혀 있어요.
- 2026-05-21 운영 대화에서는 10일로 늘리기로 했다고 해요. 언제부터인지는 적혀 있지 않아요.

위키는 2026-05-22 뒤로 고쳐지지 않아 그 뒤에 정해졌을 수 있어요. 지금 기준은 환불 안내 원본에서 보고, 거기에도 없으면 그 대화에 있던 분들께 물어봐 주세요.

출처
- 환불 안내: https://docs.example.com/ops/refund-guide
- 2026-05-21 운영 대화: 원본 링크가 기록돼 있지 않아요
```
