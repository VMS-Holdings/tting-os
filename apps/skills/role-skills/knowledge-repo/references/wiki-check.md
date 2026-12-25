# Wiki: check

A check changes nothing in the wiki. It reads, reports, and appends one entry to the change log. Its job is to bring problems to light; the wiki's maintainer reads the report and decides what to fix. Because no page is edited, run it to the end without stopping to ask.

## 1. What the script checks

```sh
python3 scripts/wiki_check.py <wiki folder>
```

If the wiki names its folders or files differently, pass `--docs <curated-page folder>`, `--index <index file>` or `--log <change-log file>`. Exit code `0`: nothing to fix. `1`: something to fix. `2`: the wiki folder or the curated-page folder does not exist.

Use the counts as printed and do not recount by hand: the script runs the same checks every time, so a result can be compared with the last one.

| Group | Name | Meaning |
|---|---|---|
| 「고칠 것」 (to fix) | `깨진 링크` | A `[[name]]`, a relative path link or a `contradictions` entry on a curated page points at a page that does not exist. A path link that starts with `/` also counts |
| | `없는 원본` | A file named in `sources` or in a `^[raw/…]` marker does not exist. An answer from this page cannot confirm its source |
| | `목차에 없는 문서` | A curated page is not in the index. To an agent that starts from the index, it does not exist |
| | `목차가 가리키는 없는 문서` | An index line points at a page that does not exist |
| | `목차 절과 폴더가 다름` | The index section a page is listed under differs from the type folder the file is in, so a path built from the section does not exist. Titles and folder names are compared without regard to case; a line under a subsection is compared with the type section above it |
| | `같은 이름의 문서` | Two or more curated pages share a name, so `[[name]]` cannot pick one |
| | `머리말` | No frontmatter; `title`, `created`, `updated`, `type` or `sources` empty; a date not in `YYYY-MM-DD`; `type` different from the folder name |
| 「볼 것」 (to look at) | `들어오는 링크 없음` | No other curated page links to this page |
| | `이견 표시` | `contested: true`, or a `contradictions` list |
| | `확인하지 못한 것` | The 「확인하지 못한 것」 section has content |
| | `뒤처진 문서` | A raw source's `ingested` date is more than 90 days newer than the page's `updated`: a source was added to `sources` and the page was not revised. `--stale-days` changes the limit |
| | `출처 하나` | `sources` has a single entry |
| | `출처 링크 없는 원본` | A raw source has no `source_url`, so an answer that uses it has no link to give |
| | `변경 이력 길이` | The change log has more than 500 entries. `--log-limit` changes the limit |

A check the script could not make prints `보지 못함` (not seen) and the reason where the count would be. This happens in a wiki with no type folders, with an index in which no section title matches a type folder, or with no index or no change-log file. A check it made only in part prints `일부 보지 못함` and the reason beside the count: `목차 절과 폴더가 다름` does so when pages are listed under a section whose title is not a type folder (subsections of a type section aside). Neither is copied into the report as a clean `0건`.

Folders and files whose name starts with `_` or `.` (`_archive` and the like) are not checked.

## 2. What you check by reading

The script ends with 「읽어서 확인할 것」: the code links written on curated pages and in the frontmatter of the raw sources those pages rely on. It cannot tell whether a link still matches the code, so open each one and give a verdict.

| Verdict | Give it when |
|---|---|
| `맞음` (matches) | On that repository's current default branch, the file the link pointed at still holds the name the page talks about (a function, a constant, a setting). Line numbers that only shifted are still `맞음` |
| `코드 근거 어긋남` (code evidence off) | That name moved to another file or was removed |
| `미확인` (unverified) | You could not open the repository (network, permissions) |

- Open every link. The three verdict counts add up to the number of code links the script printed. If you have to stop before opening them all, count the rest as `미확인` and say why: a link left without a verdict makes the check read as complete.
- A link marked `(커밋에 고정되지 않음)` was made with a branch name, so what it points at changes. Judge it the same way and carry the mark into the report.

## 3. Report

Order: to fix, the code-link verdicts, to look at. Inside a group keep the script's order, which puts what blocks or distorts an answer first.

```
위키 점검 2026-12-23: 고칠 것 3건, 볼 것 4건, 코드 근거 어긋남 1건, 미확인 있음

고칠 것
- 깨진 링크 2건: wiki/policy/refund-window.md → [[refund-faq]], wiki/howto/manual-refund.md → ../policy/refnd-window.md
- 목차에 없는 문서 1건: wiki/howto/coupon-reissue.md
- 없는 원본, 목차가 가리키는 없는 문서, 목차 절과 폴더가 다름, 같은 이름의 문서, 머리말: 0건

코드 링크 3개: 맞음 1, 코드 근거 어긋남 1, 미확인 1
- 코드 근거 어긋남: wiki/policy/refund-window.md 가 가리킨 파일에 REFUND_WINDOW_DAYS 가 없다. 지금은 refund/limits.py 에 있다
- 미확인: raw/code/2026/05/billing-retry.md 의 링크. 그 저장소를 열 권한이 없었다

볼 것
- 이견 표시 1건: wiki/policy/refund-window.md (refund-window-decision 과 어긋남)
- 뒤처진 문서 1건: wiki/glossary/grace-period.md (고친 날 2026-05-18, 가장 새 원본 2026-09-30)
- 출처 하나 2건: wiki/glossary/grace-period.md, wiki/howto/coupon-reissue.md
- 들어오는 링크 없음, 확인하지 못한 것, 출처 링크 없는 원본, 변경 이력 길이: 0건
```

- Give each finding its count and its pages, and for a broken link the missing target too, so that the maintainer can fix it without running the check again.
- A check with no finding is written as `0건`. That nothing is wrong is worth reporting too.
- `보지 못함`, `일부 보지 못함` and `미확인` are listed on their own, never folded into `0건`.
- Do not make up a fix. Where what you found shows it (where a name went, the page a mistyped link meant), say it beside the finding in a few words. Where it takes a person's judgment (which side of a disagreement holds, whether a missing page should be written), leave the choice to them.

## 4. One entry in the change log

```markdown
## [2026-12-23] lint | 고칠 것 3건, 볼 것 4건, 코드 근거 어긋남 1건, 미확인 있음
- 깨진 링크 2, 목차에 없는 문서 1, 이견 표시 1, 뒤처진 문서 1, 출처 하나 2
- 코드 링크 1개는 저장소를 열 권한이 없어 확인하지 못했다
```

- Append one entry per check, at the end, even when nothing was found: the log has to show that a check ran.
- If anything was `미확인` or `보지 못함` (a partly made check counts), end the title line with 「미확인 있음」 and say below what it was. A check that looks clean is then not read as a complete one.
- Earlier entries are not edited. With a write tool that replaces the whole file, read the current change log first and send all of it with the entry added.

## When the user asks you to fix what the check found

That is an edit: open `references/wiki-add.md` and start at its step 5. A fix the user spelled out is already their decision: skip the wait in its step 7, submit it, and say in your reply what you changed. A fix you chose yourself is shown and confirmed before it is submitted.

- Unless the user said to delete it, do not make a `깨진 링크` finding go away by deleting the link: it may point at a page that is yet to be written. Fix a mistyped name. For a page that does not exist, leave the link and ask whether to write the page.
- Do not make `이견 표시` or `확인하지 못한 것` go away by deleting the mark. A person decides which side is right, from the evidence.
