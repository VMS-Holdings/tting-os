# Learn rules from a person's edits of an agent's draft

When a person edits what an agent wrote, the edit holds rules for the next text. Find them, and apply only the ones the user picks.

## 1. Save the draft right after posting

When you post a text where people will see it (a document tool, a wiki, a PR body, a shared file), read it back at once and save it. This copy is the only baseline for comparing with what a person changes later.

- Whether a person touched the text is not decided from the last-editor or author field. An agent writes under the user's account too, so both show the user.
- Read the text the same way (tool, format) when saving and when comparing. A different way mixes format differences in as if a person had edited.
- Give every document one key. The body goes to `~/.learn-from-edits/drafts/<key>.md`; the address, the time of saving and the way it was read go to `<key>.json`. One file pair per document, because several agents sharing one temp folder have mixed up their files before.
- When the agent edits the same text again: do steps 2 to 4 first, then edit, then save the edited version as the new draft. In any other order the person's edits are buried in the new draft and never show up as a difference.
- A text without a saved draft counts as touched by a person. There is no baseline, so no rules are extracted from it. If the user hands over both the draft and the edited version, compare those.

When editing again, the sentences a person already changed are off the list of things to fix. If the text was touched by a person, or its structure has to change, show the list first (place, sentence now, sentence proposed) and get a yes.

## 2. Compare

Compare drafts that were saved at least 20 hours ago, so that people had time to edit. A draft you are about to edit again is compared whatever its age. Read the current version the same way as the draft, save it as a file, and run:

```bash
python3 scripts/edit_diff.py <draft file> <current version file> [--html] [--ignore '<regex>']
```

Each changed place is a row with a number, its kind (`바뀜` changed, `다시 씀` rewritten, `더함` added, `뺌` removed), the section, the text before, the text after, and the changed words. Table rows of the document are listed apart from its prose, because a table with many rows hides the differences in the prose. `--html` strips tags from text saved as HTML. `--ignore` may be given several times. Cells are cut at 400 characters; `--width 0` prints them whole.

- `변경 없음`: nobody has edited yet. Keep the draft, and delete it once it is 14 days old.
- The document cannot be read (deleted, no permission): delete the draft. Drafts older than 30 days are deleted too.
- Text that changes with every read, such as a "viewed at" time, is removed with `--ignore` before comparing. A row whose `표시` column says `깨진 글자` was garbled in reading. It does not count as a person's edit.

## 3. Sort

Read the rules that exist before sorting: the style rules of the target skill and the glossary. Only then can a new rule be told from a broken one. Then sort every changed place with the table "Where a correction is recorded" in `SKILL.md`. For a diff that means three kinds:

- Wording, 「표현 수정」 (the glossary and writing-rule rows of that table), becomes a rule candidate (`후보`).
- Content, 「내용 수정」 (a figure, a fact, a conclusion, a link), is dropped. It belongs to that one text. The exception is a replaced link or data source in a text that recurs: tell the user that the next text of that kind takes its figures from there.
- Make-up, 「구성 수정」 (paragraphs, sections, order, table layout), is noted as a candidate and waits until a second document of the same kind was changed in the same direction.

Details that decide the kind:

- A place that mixes wording and content: look at the wording part alone. In a sentence whose number changed, the replaced word is still a candidate.
- A word or phrase clearly replaced by another stays a candidate even when it was seen once. Drop it only when the direction of the edit cannot be read.
- A row marked `다시 씀` is not dropped as content before you have compared, one by one, which words and phrases of the old text became which words in the new one.
- An edit that matches an existing rule is a violation (`위반`): the agent broke a rule that was there. Count it; it is not a candidate.
- An edit that runs against an existing rule is a candidate, with `기존 규칙과 반대:` (against an existing rule) in front of the rule sentence.

## 4. Collect candidates and ask

Turn each edit into one rule line that also applies to other texts. Candidates pile up in `~/.learn-from-edits/candidates.json`:

```json
{"go-to-move": {"kind": "glossary", "rule": "화면을 옮길 때는 「갑니다」 대신 「이동합니다」로 쓴다",
  "examples": [{"before": "결제 화면으로 갑니다", "after": "결제 화면으로 이동합니다", "source": "<문서 주소>", "at": "<견준 날>"}]}}
```

`kind` is `glossary` (one word or phrase replaced by another), `style` (any other wording) or `structure` (make-up). Read the list before adding: if the same rule is there, add the example under its key. A draft that has been compared is deleted, since its example sentences are now in the candidates. Only a draft whose examples are in an open change proposal is kept until that proposal is merged or closed.

Show every candidate to the user, also those with a single example, and let the user choose which to apply. `structure` candidates are asked about only once examples from two or more documents have come together. Number them, one line each, so that the user can answer 「1, 3」:

```
1. 갑니다 → 이동합니다 (glossary, 예시 1개)
   > 결제 화면으로 갑니다 → 결제 화면으로 이동합니다
2. 기존 규칙과 반대: 회원 → 고객 (glossary, 예시 2개). 기존 규칙: 「고객」 대신 「회원」으로 쓴다
   > 회원 문의가 가장 많았던 → 고객 문의가 가장 많았던
```

- When a person is present, ask on the spot. Candidates that were not picked are deleted only when the user says so.
- A run without a person (scheduled, background) applies nothing. It overwrites `~/.learn-from-edits/questions.md` with the list above and ends. The next session reads that file, asks, and deletes it once answered.

## 5. Apply

- A rule that fits anyone's session goes into the skill document. The taste of this one user goes into memory.
- A `glossary` candidate goes into the glossary by the steps of `references/terms.md`.
- A skill document is changed through a change proposal (`변경 제안`: a branch and a draft PR). The skill file in use is not edited in place. If a proposal for the same purpose is open, add to it.
- The body of the proposal gives two or three before-and-after pairs per rule, with the address of the original. The "before" sentences are wrapped in a `>` quote or in backticks: they hold the very words the new rule bans, and a banned-word check would catch them. If the skill repository is public, or the original is not open to everyone who can see that repository, use made-up examples that show the same fix instead of the original sentences and address. Ask the user whether the original may be quoted as it is.
- A candidate that went into a proposal is deleted from the candidate list.
- When a text of the same kind is written anew, the model to follow is a version that shows a person's edits against its draft. Without such a version, use a document the user confirmed.

## Report

1. Documents compared, and documents a person had edited
2. Candidates collected this time, candidates piled up in total, and violations counted per broken rule
3. The address of the change proposal opened or changed
4. The candidate list, in the shape of step 4

Items 1 and 2 report on saved drafts and the candidate file. When the user handed over the draft and the edited version, give the violations, the candidate list and what was not made a candidate. With no draft to compare, the report is one line: `견줄 초안이 없다`. With no candidate, it is `새로 모은 후보가 없다`.
