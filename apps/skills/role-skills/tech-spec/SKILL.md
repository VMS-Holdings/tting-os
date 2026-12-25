---
name: tech-spec
description: Writes a design document (tech spec) from the material at hand, asking only for what is missing, adds the results of a phase or experiment to an existing one, rewrites one so that a newcomer can start from it alone, points out missing decisions, and publishes it to a document tool. Use it when a design is handed to the people who will build it. Not for result reports, PR bodies, before/after pages, product requirement documents, API references, READMEs, or the implementation itself.
---

# Tech spec

Write a design document (tech spec) for one reader: an engineer new to the team. One test settles every choice: after reading this document once, top to bottom, and nothing else, does that engineer know what is being built, why and how, and can they start development?

Existing contract and implementation documents are linked, not copied: the judgment goes in the body, the detail a developer needs stays behind the link. This skill does not write a PRD, an API reference or a README, and does not implement the design.

Write the document, the questions and the report in the language of the request, Korean by default.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- The files of this skill are for you to read. Do not tell the user to open them, and do not write as if they had them.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## Tasks

| Task | The user says | Follow |
|---|---|---|
| Write a new spec | 「테크 스펙 써줘」 | "Writing a new spec" below. `references/sections.md` for the frame and the sections; `references/questions.md` when blanks remain and the user can answer; `references/results.md` when the material holds results |
| Add results to an existing spec | 「2단계 결과 넣어줘」 | `references/results.md` |
| Rewrite a spec that is hard to start from | 「읽기 좋게 고쳐줘」 | "Rewriting" below. `references/sections.md` |
| Say what a spec is missing, without editing it | 「빠진 결정 없는지 봐줘」 | "Review" below, with 「용어」 in `references/sections.md`. List what it finds, each with its place and the question or sentence that would close it. Do not edit |
| Put a spec into a document tool, or edit one that lives there | | `references/publish.md` |

If the request makes the task clear, start. If not, ask once which it is. Adding results and rewriting edit an existing document: reread it just before editing, skip the frame choice and the full question round, and read only the extra material the edit needs.

## Template

A team template wins: follow its sections and order, and apply these rules to the sections that play the same role. Without one, the top-level sections are, in this order:

```
요약, 배경, 목표, 목표가 아닌 것, 용어, 설계, 기대 효과(선택), 일정, 논의 기록(선택), 관련 링크(선택)
```

(Summary, background, goals, non-goals, glossary, design, expected effect, schedule, discussion log, related links. A section marked `(선택)` (optional) exists only when it has something of its own to say.)

- 「설계」 is the body of the document. Anything further, such as 「평가」 (evaluation), 「위험과 되돌리기」 (risks and rollback) or 「열린 질문」 (open questions), goes inside 「설계」, not at the top level.
- Register: the one the user set for the document, or the one the team's specs use. Keep one through the document, whatever register the user chats in.

## Facts, proposals, assumptions

Keep confirmed facts, proposed design and unverified assumptions apart, so a reviewer can tell what to review.

- A confirmed fact carries a checkable source (an experiment, a query that was run, a document) and its date.
- A decision the user or the team made is kept apart from design judgment you added. Yours is labelled `제안` (proposal), and if this document is where it first appears, the text says so.
- An owner or a date that is not confirmed is `미정` (undecided) or `제안`. A date another team has not agreed to is not written as settled.
- When requirements conflict or a core constraint is missing, do not settle it yourself: ask, or move it to 「열린 질문」.
- A blank the user did not answer, or cannot be asked about, stays `미정`. Under 「열린 질문」 write how it will be confirmed and the next action, and keep writing.
- A change settled in feedback is written into the design text, not left in the conversation.

```
오프라인 평가에서 새 모델이 모든 지표에서 앞섰다. (평가 실행: eta-offline-03)
주문을 받는 시점에 조리 시간을 미리 계산해 두는 방식을 제안한다. 지금 주문 저장소의 설정과 맞는지는 아직 확인하지 못했다. 구현 전에 검증해야 한다.
```

Line 1 is a fact with its source, line 2 a proposal first made in this document, with the unverified assumption it rests on.

| Number | It carries |
|---|---|
| Measured | a checkable source and when it was measured |
| Estimated | its assumptions, its calculation with the source of the inputs, and one line on how far it can be trusted |
| Target | `확정` (settled) or `제안` |
| No basis | no number of your own: put `미측정` (not measured) or `미정`. A figure the material gave without a basis stays, as the material's figure, with what would confirm it. It is not written as a fact and not dropped without a word |

Adding `(추정)` to a number with no basis does not make it an estimate. A criterion such as latency or throughput states its measuring conditions. An unknown threshold is not invented.

## A roadmap phase is a decision

In a roadmap (frame B in `references/sections.md`), a phase ends with what was found out, not with what was built. A phase defined by what was built reads as finished the day its code is deployed.

```
| 단계 | 종료 판정 기준 | 내용 | 상태 |
|---|---|---|---|
| 1단계. 조리 시간 반영 | 가게마다의 조리 시간을 넣으면 예상 도착 시간의 오차가 줄어드는가? | 조리 시간 입력 추가 | 검증 중 |
```

- `종료 판정 기준` (exit criterion) is written as a question.
- `상태` (status) says whether the evidence that answers the question is in. Deployed experiment code does not close a phase. A deploy date goes in 「일정」; the experiment period stays in the phase, because it backs the result.

## Writing a new spec

1. Read before asking. Read everything the user gave to the end, then find and read earlier specs, release notes and evaluation records of the same system or feature.
   - Metrics and results of a mentioned experiment come from its record, not from memory.
   - If there is a repository, check the real processing flow and config files, and draw the current structure from the code.
   - Check an earlier spec against the code and later documents. A superseded spec is evidence of what was judged then, not the basis of this design. If you could not check, write that limit.
   - Note each document's link as you read it; 「관련 링크」 and the source links in the body come from that list.
2. Tell the user once what you learned and what is blank, and ask only about blanks the material does not fill (`references/questions.md`).
3. Choose the frame for 「설계」: A current and target structure, B roadmap and phases, or C one feature (`references/sections.md`). Ask, in step 2, only if the material leaves it open and the choice changes scope or design direction.
4. Show the skeleton: each section title with its main conclusion in one sentence, or, for a section that is only a table or links, a note of what it will hold. Place in it the use cases, requirements and constraints, design priorities, main changes and undecided points taken from the material.
5. Fill the sections. Spend detail where something new changes, where people disagree, and where failure is costly. Write 「요약」 last.
6. Review.
7. Save and report.

You wait for the user only at step 2, for the answers, and at step 4, if scope or design direction not yet agreed would change the result a lot. While waiting there, fill the other sections. Do not ask to confirm a direction the user already set, or repeat a step 2 question. If the user cannot answer, wait at neither: say in a few lines what you found and what is blank, then write the whole document.

Skeleton lines are sentences, and an unknown is written as unknown:

```
# 배경
   → 예상 도착 시간이 실제보다 평균 9분 짧게 나와, 문의 열 건 가운데 세 건이 도착 시간 문의다.
# 목표
   → 예상 시간과 실제 시간의 차이를 줄인다. 목표값과 평가 방법은 아직 미정이다.
```

## Rewriting

Find the gaps in wording and in the explanation of the design with the review below, and fix them. Decisions already in the document are not changed. Where the document gives no basis, leave a question instead of inventing content. Write each question out once, in one list; the body points to it and does not restate it.

When you were given only part of the document, what that part does not say is not `미정`: it may be settled in a section you did not see. Keep `미정` for what the text itself says is undecided, and put the rest in the list as things to check before building.

Polishing sentences while the content stays is a job for the `writing` skill.

## Review

Read the text once, top to bottom, as the new engineer. Look for these six one at a time; a writer's eye passes over them.

1. Terms nobody explained. Judging while reading misses most: first collect every candidate by the criteria under 「용어」 in `references/sections.md`, then judge each.
2. Requirements with no counterpart. Each core requirement has a design that meets it and a way to verify it. An implementation method stated as a requirement is split into the requirement and the design choice. Items left undecided or out of scope carry a reason.
3. Status and grounds of decisions. Find a proposal of yours written as an agreed decision; an important design choice with no reason or no interface contract; a schedule shared by several teams that names no owner or no prerequisite; a settled change missing from the text. What you cannot ground stays as a question.
4. Numbers with no basis: a measurement without a source, a value presented as an estimate without grounds.
5. One fact in two places. The same schedule, criterion, metric table or explanation twice: keep one, link from the other.
6. Folded conclusions. With every fold closed, can the design still be judged?

## Save and report

- With a local draft requested or no destination named, save a markdown file and stop. Folds, callouts and other document-tool blocks become their markdown equivalents.
- Upload to a document tool only when asked, by `references/publish.md`.
- A spec that replaces or continues an earlier one says what changed, even as a local draft. If marking the earlier one as superseded is still to do (this one is only a draft, or the earlier one is not yours to edit), report it as a follow-up.
- Report the document's address or file path and, in one line, what the review changed: 「뜻을 설명하지 않은 약어 3개를 용어에 넣고, 출처 없는 수치 1개를 `미측정` 으로 바꾸고, 접혀 있던 결론 2곳을 밖으로 꺼냈어요.」
