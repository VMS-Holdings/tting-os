# Wiki: add a fact, edit a page, set up a wiki

A sentence in the wiki ends up in the answers of many people and agents. So only confirmed facts go in, and a person sees the change before it is submitted.

Add to the wiki only when the user asked for it. Learning a new fact while doing other work is not a reason to add it on your own.

The steps below add to an existing wiki, and "File formats" at the end gives the shapes they write. For a new wiki, start at "New wiki".

## 1. Facts and evidence

Write what the user pointed at as one to three facts, each with at least one piece of evidence.

Counts as evidence:

- code merged into the default branch, given as a link pinned to a commit;
- a merged change request (PR);
- a thread in a public chat room, or a document anyone can open.

Does not count:

- code that is only on a working branch, and uncommitted changes. Add the fact after it reaches the default branch;
- a private chat room, a one-to-one conversation, a document with restricted access;
- a guess or reading made in this session. What a person confirmed needs a link to where they said it.

Confirm the structure and values of data by querying them yourself, and code behavior and constants by reading the file. Drop every fact that is left without evidence, and tell the user which ones you dropped.

A code link has the shape `<repository URL>/blob/<40-character commit>/<path>#L<start>-L<end>`. Take the commit of the default branch and confirm the file exists at that commit before building the link:

```sh
file=<path from the repository root>
git fetch -q origin main && sha=$(git rev-parse origin/main)
git cat-file -e "${sha}:${file}" && echo "$(gh repo view --json url -q .url)/blob/${sha}/${file}"
```

- Keep the braces in `${sha}`. In zsh, `$sha:path` reads what follows the `:` as a modifier and the command breaks.
- If `git cat-file -e` fails, the file is not on the default branch: it is not evidence.
- Replace `main` if the default branch has another name.

## 2. Does it belong in the wiki

Leave out:

- what the code says by itself. What a function does is in the code. The wiki holds the reasons, limits and pitfalls that take reading several places to learn;
- a value that changes. In place of today's wording, figure or setting, write where to look it up. A limit or default fixed in code may be written with the day it was checked, as in 「2026-12-23 기본 브랜치 기준」;
- a discussion that is not settled. It is not written as the current policy;
- a passing remark, a minor detail, anything outside the wiki's scope;
- a change that only rewords an existing page. With nothing newly confirmed, a reworded sentence can shift in meaning and nothing would catch it.

If nothing is left, submit nothing and tell the user why. A page is not built on thin content.

## 3. Find the page on the same topic

A second page on a topic that already has one is the most common accident.

1. In the index, find the type section the topic belongs to and any line on the same topic.
2. Whatever the index shows, search the curated-page folder once, file names and bodies, for the key words: the Korean name, the code identifier, the English abbreviation. A page missing from the index does not turn up in step 1.
3. Read the body of what you found.
4. Check the change log for an earlier decision not to add this topic: `grep -n -A2 '\] skip |' log.md`. If the reason given then still holds, do not repeat the investigation.

If no type folder fits, do not create one: ask the user. Name a new file the way the other files in its folder are named.

## 4. Verdict

| Verdict | When | Do |
|---|---|---|
| `기존 문서 수정` (edit an existing page) | A page on the topic exists and the new fact does not clash with it | Edit the matching section of that page. No new page and no new section on the same topic |
| `새 문서` (new page) | No page on the topic exists, and the topic appears in two or more sources or is the main point of one | Write the page in the folder of its type and add one line to the index |
| `어긋남` (conflict) | The page says something different from the new fact | See "When the page and the new fact conflict" |
| `넣지 않음` (not added) | It is already written, or step 2 left nothing | Edit no page. If you investigated and decided against a page, leave a `skip` entry with the reason in the change log |

### When the page and the new fact conflict

- Look at the dates first. If the later source says that it replaces the earlier statement, as a decision record does with 「기한을 14일에서 7일로 줄인다」, edit the page. Log it as `correct`, with what was wrong and what replaced it.
- If the sources do not tell which statement holds now, do not choose. Write both, each with its date and source, under the page's 「확인하지 못한 것」 section and set `contested: true` in the frontmatter. If the other side is another page, put that page's name in `contradictions`.

## 5. Edit

You edit curated pages, the index and the change log. `raw/` only gains new files.

The curated page, its index line, one change-log entry and any new raw-source file go into one commit. Split up, they leave the index and the log out of step with the page.

Raw sources

- One file per piece of evidence, in `raw/<kind>/<yyyy>/<mm>/`. Frontmatter: `source_url` (the link from step 1), `ingested` (today), `type` (the kind), `title`. Body: the passage that is the evidence, copied word for word.
- `<yyyy>/<mm>` is the month the content was discussed: the last edit of a document, the first message of a conversation, the merge of a code change, and the day of adding when none of these is known. People look material up by period there.

Curated page

- Each edit sets `updated` to today and adds the new raw-source path to `sources`.
- A page with three or more sources gets a `^[raw/…]` marker at the end of each paragraph whose claim comes from one particular source, so a reader can trace a claim without reading every source. With fewer sources the marker is optional.
- A fact confirmed in code carries the day it was checked in the body, as in 「2026-12-23 기본 브랜치 기준」.
- A page that describes code behavior keeps one code link, to the place that shows the behavior best. A later check uses that link to see whether the page still matches the code. A page with no matching code (organization, policy, terms) has none.
- Do not explain again what another page explains: link to it with `[[name]]`.
- Put pitfalls in the body as warnings: the unit of a value, data that needs de-duplicating, data that holds only a sample, a column that is always empty. A wiki is worth more for these than for a listing of structure.
- What you could not confirm is not made up. Say what needs confirming under 「확인하지 못한 것」. Leave the section out when there is nothing to confirm.
- Write or change the reason for a decision, and the alternatives it weighed, only when the user told you them. A reason the agent guessed does not go on record as the decision's reason.
- The body of a decision record that is already in the wiki is not edited. A decision that changed is written as a new decision page.
- A new page links to two or more related pages, and one related page links back to it. A page with no link from another page shows up in the check as `들어오는 링크 없음`.
- Split a page into linked sub-topics when it passes about 200 lines. Move a page whose content is fully replaced to `wiki/_archive/` and take its line out of the index.

Index

- Add or change `- [[name]]: one-line summary` in the section of its type. Put the words someone would search for into the summary: the Korean name, the code identifier and the English abbreviation together. The answering agent picks pages from this line alone.
- In an existing line, change only what this addition confirmed. Where the rest of the line does not match the page, leave it and report it in step 7.
- Keep each section in alphabetical order of name. A line then has exactly one place, and an existing line with the same name is in plain sight there.
- Past 50 lines in one section, add subsections (`###`) under that type section, by first letter or sub-topic. Leave the type section's title alone: paths are built from it. Past 200 lines in the whole index, keep a separate `_meta/topic-map.md` that groups pages by topic.

Change log

Append `## [YYYY-MM-DD] <action> | <target>` at the end of the file, with detail on the lines below when there is any. Earlier entries are not edited.

| Action | When | Write below it |
|---|---|---|
| `create` | A new page was written | |
| `update` | Content was added to an existing page | What was added |
| `correct` | An existing statement was wrong and was fixed | What was wrong and what replaced it |
| `skip` | It was decided not to keep this as a page | The reason, so that the next person does not repeat the investigation |
| `archive` | A replaced page moved to `wiki/_archive/` | What replaces it |
| `lint` | A check ran | The shape given in `references/wiki-check.md` |

Past 500 entries, the oldest are split off into `log/log-<first date>--<last date>.md`. Counting and moving by hand goes wrong, so leave that to the wiki's tooling or its maintainer and only append.

A write tool that replaces the whole file: read the current index or change log first, and send all of it with your line added. Sent unread, it wipes the list that was there.

## 6. Check

```sh
python3 scripts/wiki_check.py <wiki folder>
```

The script prints 「고칠 것」 (to fix) and 「볼 것」 (to look at), and exits with 1 while anything is left to fix.

- Clear every 「고칠 것」 finding that comes from the pages and index lines you touched. Findings on pages you did not touch are not fixed here: report them in step 7.
- Do not clear a `깨진 링크` (broken link) finding by deleting the link unless the user told you to. Fix the name if it was mistyped. If it points at a page nobody has written yet, leave it and report it in step 7.
- Run the wiki's own check tool too, if it has one. A change that fails a check is not submitted. A check you could not run is reported in step 7 as not run.

## 7. Show it and wait

Show the user the list below and ask whether to submit. Until they answer, push no branch and open no change request: once a change is in, undoing it takes another change.

- the verdict and the pages edited
- what changed (`git diff`)
- the evidence link for each fact
- what was dropped or could not be added, and why
- the check results, and any check that did not run
- the title of the change

If they ask for changes, make them and go back to step 6.

## 8. Submit

- Use the route the wiki's rule file sets. If it sets none, create a branch and open a change request. Do not push to the default branch and do not merge it yourself.
- Title: `추가: <page title>` or `수정: <page title>`. If the wiki covers several areas, put `[영역]` in front.
- Body: the verdict, what was added, the evidence link for each fact, what was dropped or could not be added and why, and which piece of work this came out of.
- Add the label that marks a change as submitted by an agent, so it can be told apart from a person's.
- A write request that times out may or may not have been applied. Do not report it as failed: read the wiki again to see, then decide whether to send it again.
- When the change request is open, give its address and stop. If you got stuck on the way, say how far it went (branch, change-request address) and why. Do not end half done without saying so.

## Wiki in another repository

```sh
tmp=$(mktemp -d) && gh repo clone <owner>/<wiki repository> "$tmp/wiki" -- --depth 1
```

- Clone into a temporary folder, not into the repository you are working in. Then read the wiki's rule file and index and start at step 3.
- From a shallow clone, open the change request with `--head`, as in `gh pr create --head "$(git branch --show-current)"`. Without it `gh` does not find the pushed branch and stops with "must first push the current branch".
- Delete the temporary folder only after the change request's address has come back.

## New wiki

Create the default shape with an empty `index.md` and `log.md`, and write the rule file first. The rule file states what the wiki covers: nothing outside that scope becomes a page, so without a written scope there is no telling what to let in. It also says where this wiki differs from the defaults and where to ask about what the wiki lacks.

## File formats

These are the defaults for what the rule file leaves open.

- File names use lower-case English letters, digits and `-`. The name of a curated page is unique in the whole wiki, because a link finds its page by name alone.
- Curated pages link to each other with `[[name]]`, or `[[name|shown text]]` to change the visible text.
- `<kind>` in a raw-source path is the kind of origin: `doc` for a document, `chat` for a conversation, `code` for code and change requests, `other` for the rest.

Choose page types to fit what the wiki covers. The default is four:

| Type (folder) | A page holds |
|---|---|
| `policy` | A policy or rule: what it fixes, where and when it applies, the key rules and exceptions, links to the decision behind it and to related procedures |
| `decision` | A decision record: the decision in one sentence, the problem it answered, the alternatives weighed and what was traded off, the conclusion and its reason, the date and who decided, links to the policies it created or changed |
| `howto` | A procedure: when to use it, what must be in place first, numbered steps, how to verify and how to undo, links to related policies and terms |
| `glossary` | A term: a definition in one or two sentences, what the team means by it and where it is used, links to related terms and policies |

A curated page starts with this frontmatter:

```yaml
---
title: 환불 기한 정책
created: 2026-03-02
updated: 2026-05-18          # the day of the latest edit
type: policy                 # the name of the folder the page is in
sources: [raw/doc/2026/03/refund-guide.md, raw/chat/2026/05/refund-thread.md]
contested: true              # only while a disagreement is unresolved
contradictions: [refund-window-decision]   # names of the pages that conflict with this one
---
```

A raw source is this frontmatter followed by the original text:

```yaml
---
source_url: https://docs.example.com/ops/refund-guide   # the link back to the original
ingested: 2026-03-02         # the day it entered the wiki
type: doc
title: 환불 안내
---
```

The index has one section per type, titled exactly like the type's folder, so that a path can be built from a name and its section (`wiki/<section title>/<name>.md`):

```markdown
## policy
- [[refund-window]]: 환불 기한. 결제 후 7일, 사용 이력이 있으면 일할 계산 (REFUND_WINDOW_DAYS)
```

The change log gets one entry per change:

```markdown
## [2026-05-18] update | refund-window
- 일할 계산 규칙을 더했다.
```
