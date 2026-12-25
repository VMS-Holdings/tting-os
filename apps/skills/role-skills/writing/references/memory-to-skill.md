# Move what memory holds into a skill document

Memory is read only in one person's sessions. What fits anyone's session has to be in a skill document, or other sessions walk into the same pitfall.

Memory was written by an earlier session, so it is not independent evidence. It can differ from today's code and data: every sentence that is moved is checked again.

Move one topic at a time. Several topics in one change proposal (`변경 제안`) make it too large for a reviewer to read. If the user did not name the topic, show a table with the number of entries and the target skill per topic, and let the user pick one. If a proposal on the same topic is open, continue it instead of opening a new one.

## 1. Sort

Read the body of every memory to its end, not only its line in the index. Give each entry one of six verdicts:

| Verdict | Criterion | Handling |
|---|---|---|
| `옮김` (move) | A fact, pitfall, procedure or decision rule that fits anyone's session | Go to step 2 |
| `이미 있음` (already there) | The target document says the same | Not moved. Listed in the proposal body |
| `개별 이력` (single history) | The result of one experiment, a rejected proposal, the design history of one piece of work | Not moved |
| `개인 선호` (personal preference) | How one person wants the agent to work: report format, way of approving | Not moved |
| `재현 안 됨` (not reproduced) | In step 2 it does not reproduce with today's code or data | Not moved. The grounds go into the proposal body |
| `넣을 문서 없음` (no document to hold it) | It fits anyone, and no skill document exists for it | Not moved. Listed in the proposal body |

- A memory that carries a type field whose value is about the user personally (for example `type: user`) is `개인 선호`.
- When only part of a memory is `옮김`, move that part, and put the range in parentheses after its title in the proposal body: 「(배포 절만)」, 「(시각 환산 제외)」.
- When memory and an existing rule of the target document say the opposite, find out which is the newer version. If the skill is newer, change nothing and note it in the proposal body.

## 2. Check again

Look at the evidence yourself for every entry sorted as `옮김`.

- Code: after `git fetch origin`, read it with `git show origin/main:<path>` or `git grep <pattern> origin/main`. The local working tree may be on another branch and is not evidence.
- Data: read-only queries, with the period narrowed to 1 to 3 days. Schemas and view definitions are checked through metadata.
- Tool behavior: the tool's description and read-only calls. Do not reproduce by a call that writes.

Write the outcome per entry as one of three marks. The reviewer sees from the mark what can be trusted.

| Mark | Meaning | How the document states it |
|---|---|---|
| `확인함` (confirmed) | Confirmed as it is in today's code or data | As an assertion |
| `코드와 다름` (differs from code) | The content holds, and the value differs from today's code or data | With the value from code and data. The proposal body shows both values side by side |
| `확인 못 함` (could not confirm) | There was no way to check it this time | A figure observed once is left out or given only as a case. The proposal body says what was checked and how far |

## 3. Change the document

- Write only what is true now. Who met it when, and when it changed, stay out. A case figure needed for a judgment goes in short parentheses.
- If it fits into an existing section in a line or two, put it there. A larger bundle becomes a new document that the skill's `SKILL.md` points to. Use the sentence endings and table format of the target document.
- A proposal that changes a document does not also carry a code change that alters behavior. If a script or query of the skill does not match the document, note it in the proposal body and handle it separately. If it has to go in together, run it and write down the result.
- Before putting the proposal up, compare every moved sentence against three things once more: the original memory (did a condition or exception get lost, so that it says something else), code and data (is it the value confirmed in step 2), the existing rules of the target document (does another section say the opposite).

The body of the change proposal has the sections below in this order. A section with no entry is left out. In 「옮긴 항목」 the title of a memory is copied exactly as the index has it: a shortened or reworded title cannot be found again when the memory is tidied.

```markdown
## 요약
메모리 「<주제>」 <전체 수>개 가운데 누구의 세션에나 맞는 <옮긴 수>개를 `<스킬>` 에 옮긴다.

## 변경 내용
- `<파일>`: <더한 내용>

## 옮긴 항목
| 메모리 | 대상 | 근거 |
|---|---|---|
| <메모리 제목> | `<파일>` <절 이름> | 확인함 |
| <메모리 제목> (<옮긴 범위>만) | `<파일>` <절 이름> | 코드와 다름 |

## 코드와 달랐던 항목
1. <무엇>: 메모리는 <값>, `<경로>` 는 <값>이다. 문서에는 <쓴 값>으로 적었다.

## 확인 못 한 항목
1. <확인 못 한 것> (<확인한 범위>는 확인)

## 옮기지 않은 것
| 판정 | 개수 | 메모리 |
|---|---|---|
| 이미 있음 | <수> | <제목 나열> |
| 재현 안 됨 | <수> | <제목>. <재현하려고 돌린 조회나 읽은 파일 한 문장> |

대상 문서가 코드, 데이터와 맞지 않지만 이 제안에서 고치지 않은 것
1. <스킬의 어느 파일이 무엇과 다른지>
```

Sections: `요약` summary, `변경 내용` what changes, `옮긴 항목` entries moved (memory, target, mark), `코드와 달랐던 항목` entries that differed from code, `확인 못 한 항목` entries that could not be confirmed, `옮기지 않은 것` the entries that step 1 sends to the proposal body: `이미 있음`, `재현 안 됨`, `넣을 문서 없음`. `개별 이력` and `개인 선호` are counted in the report to the user only. The closing list names where the target document does not match code or data and was not fixed in this proposal.

When the change has to be reviewed sentence by sentence, do not hand over the raw diff. Write a separate text in the order of file and section that spells out 「추가한 항목」 (added), 「변경한 항목(고치기 전과 뒤)」 (changed, before and after) and 「삭제한 항목」 (removed), and collect comments on that. Right before the merge read the comments again and apply any that came after your last read. Merge only a proposal the user told you to merge.

## 4. Tidy the memory after the merge

Only after the proposal is merged. Memory files are not deleted. They are moved to a backup folder next to the memory folder: `memory-moved-to-skills/<proposal number>/`.

1. Candidates are the memories in 「옮긴 항목」 whose title has no parentheses after it, and those sorted as `이미 있음`. Those with parentheses, moved in part, stay. Cutting a memory down to what is left is done only when the user asks.
2. Read the body of each candidate and confirm that all of it is in the target document. If a detail is left that the document does not have, the memory stays. Removing it unread loses that detail.
3. If another memory points to a candidate, read the sentence that holds the link and check that it still makes sense after the move.
4. Show the user the list to move and the list to keep, and get the answer that the move may go ahead.
5. Copy to the backup folder; take the line out of the index and keep the removed line in the backup folder; delete the original last. In this order a failure halfway still leaves either the original or the copy.

## Report

Whatever else the request asked for, the answer closes with these items in this order. An item the proposal body above already shows is not repeated.

1. The address of the change proposal that was put up
2. Entries moved and entries not moved, per verdict
3. The `코드와 다름` and `확인 못 함` entries
4. Scripts or queries of the target skill that do not match code or data and are to be handled separately
5. If step 4 was done: files moved, memories kept, the path of the backup folder
