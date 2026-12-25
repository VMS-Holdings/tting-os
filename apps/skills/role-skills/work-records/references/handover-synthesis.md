# Handover stage 6: counting and weaving

Cards are many and small. This stage binds them into stories of a size a reader can keep in mind. The text has three levels. The body of the document is written from the first two; evidence goes only into collapsed blocks and the source index.

1. Key contributions (`핵심 기여`): 3 to 5 threads that run through the whole period.
2. Project stories: per project the problem, the person's part, the course of the work, the result, what remains and what was learned.
3. Evidence: cards and links to the records.

## Order

1. Merge workstream names. Even with candidates fixed beforehand, the same work ends up under different names. Count the names per project and write a mapping that merges them into 3 to 7 per project, in `workstreams.json` as `{project: {original name: merged name}}`. The card files are not edited.
2. Count. Gather the cards (`cards/*.cards.jsonl`, `review/included.cards.jsonl`) and the stats into `index/overview.json`. Every count in the document is taken from this file. Count with `jq` or a short script, not by estimate.
3. Write the table of names, `synthesis/names.md`.
4. Write the project stories, `synthesis/projects/<name>.md`. One subagent per project works; give several projects with few cards to one.
5. Read all the stories and write the outline, `synthesis/outline.md`, yourself.
6. Show the person only the key contributions and the role paragraph of the outline, and ask whether the direction is right.

## What `index/overview.json` counts

- The period; fragments per source, with team context counted apart; sources that were not read, with the reason.
- The totals per class, and the number of masked secrets.
- The number of automated runs.
- Per project: cards, `actor: me` cards, span, workstreams, cards per source, work in progress, people who appear, successor.
  - The span runs from the earliest to the latest date among the project's cards. Dates outside the period are not counted.
  - Work in progress means cards whose `status` is `in_progress` or whose `next` is filled.
  - A project for which no successor was given gets 「미정」 ("undecided").

## Table of names

A card's `people` holds names as the record wrote them, so one person appears under a display name, a Korean name and an English name. Fix one spelling per person before writing the stories.

```markdown
| 문서에 쓸 표기 | 원문에 나온 다른 표기 |
|---|---|
| 홍길동 | gildong, Gildong Hong, 길동 |
```

The columns are the spelling used in the document and the other spellings found in the records.

- No honorific such as 「님」. The person is not in the table.
- Where two or more people share a name, or it is not certain who is meant, write the name alone and do not tie it to an account.

## Project story

```markdown
# <사람들이 부르는 프로젝트 이름>

한 줄 요약: <무엇을 바꾸려 했고 지금 어디까지 왔는지 한 문장>

## 문제
<왜 시작했는지 두세 문장> [근거: card_id, card_id]

## 본인이 맡은 부분
<팀 안에서 본인의 몫. actor: team 카드는 맥락으로만 쓴다> [근거: …]

## 흐름
<시작, 전환점, 지금. 3~5단계로 줄인다> [근거: …]

## 결과
<수치가 있으면 수치로. 없으면 「수치로 확인한 결과는 없다」> [근거: …]

## 남은 일
<다음 사람이 바로 해야 할 일과 막힌 것> [근거: …]

## 배운 점과 고민
<thinking 칸과 decided, abandoned 카드에서> [근거: …]
```

The sections are: one-line summary (what the project set out to change and where it stands), the problem (why it started, two or three sentences), the person's part, the course of the work in 3 to 5 steps (start, turning points, now), the result, what remains (what the successor has to do first, and what is stuck), and lessons and concerns (from the `thinking` field and from `decided` and `abandoned` cards). Every section ends with its evidence as card ids.

- Ten cards can become one sentence. Merge cards that repeat the same work. Cards in which different sources recorded the same work (a session and a change request, an issue and a thread, a thread and a meeting note) are merged here too, and the merged sentence keeps every card id as evidence.
- Cards that did not affect the result (installing a tool, setting up an environment, a plain lookup) are left out of the story. If one is a procedure the handover needs, it goes to the operating procedures of the document.
- The project name is what the team calls the project, not the repository name. Take it from document titles, the issue project's name or channel names.
- Write the result so that what the person's role counts as an achievement (`references/handover-roles.md`) shows in it.

## Outline

```markdown
# 개요

## 역할
<팀에서 맡은 역할 한 문단. 직무, 주로 맡은 영역, 동료들이 무엇을 물으러 왔는지>

## 핵심 기여
1. <줄기 이름>: <두세 문장>. 관련 프로젝트: A, B

## 직무 관점에서 본 강점
<직무의 성과 항목 가운데 근거가 많은 것 두세 가지>

## 인수인계 우선순위
1. <가장 먼저 넘겨야 할 것과 까닭>

## 프로젝트 지도
| 프로젝트 | 한 줄 요약 | 상태 | 이어받을 사람 |
```

The sections are: the role (one paragraph: the job, the area mainly held, what colleagues came to ask), key contributions (thread name, two or three sentences, related projects), strengths seen from the role (two or three of the role's achievement items that have the most evidence), handover priorities (what to hand over first and why), and the project map.

- A key contribution is named for what it set out to change, not for a project. One thread can hold several projects.
- Key contributions are chosen by impact. Work with a large decision or result comes first even when it has few cards.
- Handover priority is the order in which stopping causes damage: what is tied to the person's account, promises with a date and systems in operation come first.
- Every sentence of the outline comes from a project story. No new fact is added here.
- Where the successor in the project map is 「미정」, write 「이어받을 사람 미정」.
