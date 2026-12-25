# Filling the sections

Open this to choose a frame, to fill sections of a new spec, or to fix sections of an existing one. Section names are those of the template in `SKILL.md`.

## Rules across sections

### One fact, one home

Give each fact one home and link to it from everywhere else. Kept in two sections, it gets corrected in one and goes stale in the other.

| Fact | Home |
|---|---|
| A phase's description, exit criterion and status | the roadmap table and the phase's own text |
| Owners and execution dates | 「일정」 |
| A metric's definition, how it is measured, detailed pass criteria | 「평가」, or one linked evaluation document |
| The outcome to reach and the key success criterion | 「목표」 |
| Observed values and the verdict | the phase's 「결과」 |

- If an existing roadmap table already tracks owners and dates, keep using it. 「일정」 keeps its heading, and its first sentence links to that table (「개발과 배포 일정은 로드맵 표에서 관리한다」). Add only release dates shared across phases that the table lacks.
- The comparison of alternatives and its reasons are written once, not repeated across 「대안과 선택 이유」, 「위험과 되돌리기」 and 「열린 질문」. Remove only copies of the same explanation; content with a different role stays.

### Folds and callouts

| Fold | Keep visible |
|---|---|
| Full schemas, config files, SQL, calculations, raw-data tables, case details, full metric lists, the backlog | Conclusions, the grounds for a judgment, the structure overview, risks, the interface contracts and exception behavior needed to judge the design, short representative cases |

- A fold is for the reader who wants to reproduce something. It is not a way to hide length.
- A fold's title names what is inside: 「가게 유형별 지연 집계와 계산 과정」.
- If the body without folds runs past six A4 pages, cut it or split the document. Six pages is a ceiling, not a length to reach.
- At most one callout per section.

### Conclusions and interpretation

- A top-level section that has prose states its conclusion in its first paragraph. A section that is only a glossary table, a schedule or links gets no ceremonial conclusion.
- A table of measured or compared numbers gets one line of interpretation under it. A table that is itself the content (glossary, schedule, risks and responses) gets none.
- Do not open interpretations with a fixed label. A repeated 「이 표가 말하는 것」 reads as stamped from a template. Write the conclusion as a sentence, and if the same lead-in shows up more than twice in a document, change it.

```
✗ **이 표가 말하는 것**: 조리 대기가 지연의 62%다.
✓ 지연 21분 가운데 13분(62%)이 조리 대기다. 배달 경로를 줄여도 지연의 절반 넘게 남는다.
```

### Figures

- Draw a flow in which three or more components interact. Write design intent and exception behavior as prose.
- A node shows its name and what it does: `order-router<br>주문을 창고에 배정`, not a bare `order-router`.
- Draw the current and the target structure in the same layout, so the change can be compared.
- Color marks only what changes. In the target figure, new nodes and modified nodes are told apart and unchanged nodes keep the default look. Use color only to separate meanings, at most three or four per figure.
- Right under the figure, one line says what to look at: 「붉은 노드가 이번에 새로 만드는 부분이다」, 「재고 서비스는 수량을 확인하는 데까지만 관여한다」. That line also says what the colors mean; do not add a legend node.
- Label an edge that matters to a design decision with the data or request it carries. When call order is the issue, use a sequence diagram. When the boundary of responsibility between teams or systems is the issue, use group boxes with labels.
- More than 10 nodes: split the figure by layer.
- In a Mermaid flowchart, wrap Korean labels in double quotes (`A["주문 접수"]`), on edges and groups too: an unquoted label with parentheses or a leading slash breaks the figure. Leave the labels of a sequence diagram unquoted, because it prints the quotes. A line break inside a label is `<br>`.

## 「요약」

For the person who reads nothing else. Three to five sentences, in this order:

1. What will be done. If results are in, what was judged.
2. Which problem makes it necessary now.
3. What gets better, with one line on the change users will notice.

```
모든 창고가 함께 쓰는 재고 동기화 서비스를 제안한다. 지금은 창고마다 동기화 스크립트를 따로 운영해서, 창고를 하나 더할 때마다 같은 개발과 배포를 되풀이한다. 하나로 모으면 새 창고의 재고가 주문 화면에 더 빨리 반영될 것으로 기대한다. 실제 효과는 시범 운영으로 확인할 예정이다.
```

- Keep the expected effect apart from what is not yet confirmed, as the last two sentences of the example do.
- Common failures: it opens with background and the conclusion arrives in the fourth paragraph; it summarizes the table of contents (「이 문서에서는 ~를 다룬다」); the change users notice is missing and only engineering convenience is left.

## 「배경」

Answers 「왜 지금인가」 (why now).

- Contents: why the problem is still unsolved; earlier attempts and why they failed or fell short; the evidence (a cost table, metrics, user feedback, a concrete list of the operating burden); what waiting costs; links to precedents in other organizations.
- Common failures: "it is inconvenient" with no data; numbers with no source or calculation, with measured, estimated and target values mixed; a table with no interpretation.
- An estimate is not removed. Its limit goes in one line under the table: 「이 수치는 올해 단가로 추정한 값이라 달라질 수 있다. 창고가 늘 때마다 같은 비용이 한 번씩 더 든다는 논지는 그대로다.」

## 「목표」

Sets the criteria for judging that the work is done.

- Two to four goals, numbered, each a subheading with one or two paragraphs. They do not overlap. None stops at "gets better": say what changes and by how much.
- A target that is not decided links to the question that will settle it.
- Common failures: the goals are a task list (「A 를 만든다」 is a plan, not a goal); eight goals in a row, so the priority is gone.

## 「목표가 아닌 것」

Guards the scope against "while we are at it".

- Pick what a reviewer would ask "why are we not doing this?" about. An item nobody would ask about only takes up room.
- Each item has one line saying why it is out; without the reason it does not protect the scope. If it is for later, say when and where.
- Draw the boundary of responsibility with neighboring components here, for example 「주문을 어느 창고에 배정할지는 이 서비스가 정하지 않는다」. Where several components meet on one screen, "whose job is this" otherwise comes back at every review.

## 「용어」

A two-column table, `용어 | 설명`. A term used repeatedly goes in the table. A term used once is explained where it first appears. No definition lives in both places. Spelling out an English abbreviation is not an explanation: give the role or the meaning.

To find unexplained terms after writing (review item 1 in `SKILL.md`), collect every candidate, then filter.

Collect:

- English abbreviations of two letters or more (`TTL`, `DLQ`, `SLO`)
- backticked identifiers that are concepts, not field names or config keys
- names of systems, models and platforms that only the team knows
- Korean words that are jargon of the field (`멱등`, `백필`, `정규화`)
- metric and evaluation terms (`baseline`, `attribution`, `홀드아웃`, `가드레일`)
- words coined inside this project

Leave out:

- words that appear only in section titles
- a figure's node ids, color codes, addresses, and identifiers inside code blocks. A concept word visible in a figure label stays in
- common English words (`Online`, `Type`, `Score`)
- words the body has already explained once

For each candidate ask whether the new engineer knows the word without looking it up. If not, explain it in the table or at first use.

## 「설계」

The body of the document.

### Choose a frame

| Frame | Choose it when | 「설계」 holds |
|---|---|---|
| A. 「지금 구조와 바꿀 구조」 (current and target structure) | a system or pipeline is being changed or moved | the current structure (figure) and its limits → the target structure (figure) → a phased rollout plan |
| B. 「로드맵과 단계」 (roadmap and phases) | a long improvement runs through a series of experiments | the roadmap table → for each phase: why, what changes, detail, experiment record, result |
| C. 「기능 하나」 (one feature) | one feature is added | API spec, schema change, migration method, what the teams working alongside must be told, checklist |

- A: how many layers the system is described in comes from the material and the user's answers. Do not fix layer names in advance and force the project into them. One figure per layer.
- C: write only as much of its row as the feature needs. Do not manufacture a current and a target structure.

### From use case to verification

The text runs from what a user must be able to do, through the design, to how it is verified. Work the following into the existing subsections as needed; they do not each need a heading or a table.

- Use cases: what outside users must be able to do, and also the internal users who operate or extend the feature. Do not copy the PRD: restate it as the behavior this system takes on.
- Requirements: the behavior and quality constraints that are needed, kept apart from the way they are implemented. 「Redis 를 쓴다」 is a design choice. 「의존 서비스가 실패해도 기존 결과를 돌려준다」 is a requirement. If a prescribed technology is a real constraint, give its basis.
- Scope and priority: what is met now and what a later phase covers. Tie each core requirement to the design that meets it and to how it is verified; give a reason for what is left out. For a complex design, use a table `요구사항 | 대응 설계 | 검증 방법 | 이번 범위`.
- Design intent: what wins when conditions such as cost and quality pull against each other. Do not hide the places where the requirements and the reasons for a design choice part ways.

### Contracts and alternatives

- At an API or data boundary, write what the input and output mean, the required conditions, who provides and who consumes, and the exception behavior and compatibility conditions this change touches. An important contract may be shown as a short schema or a function signature. Do not copy the whole existing implementation.
- Next to the chosen method, write why it was chosen, the alternatives that were actually considered, and why each was not chosen. Use a comparison table (`대안 | 장점 | 단점 | 선택 여부`) only when the alternatives differ in a way that matters. Do not invent alternatives to fill the table.
- If an experiment or a prototype result backs the choice, link its conditions and limits with it.

### Frame A: current and target structure

In this outline and the one for frame B, the left column is what the document holds and the right column says how to write it.

```
지금 구조
  <층 1>                     the figure of the layer today, and its limits
  <층 2>                     ...
바꿀 구조
  전체 구조의 그림             color only on the nodes that change
  핵심 설계와 계약             in the body
  스키마 전체, 설정, 원자료     folded
단계별 도입 계획
  0단계(선행 조건), 1단계, 2단계 ...
```

- Each layer answers four things: what comes in, what it does, what goes out, where it is stored.
- Treat exception paths on their own; a figure of the normal flow leaves them out. Write what happens to a request with no result from the previous stage, an item whose input is empty, a rare request whose result cannot fill a screen. Give the share of such requests if there is a source; otherwise write `미측정`.
- Show behavior with real input, as representative cases: `책 세 권이 한 창고에 다 있는 주문` and `두 창고로 나뉘는 주문`. A short case needed to understand a contract or an exception stays in the body. The full list of cases and the steps to reproduce them are folded.

### Frame B: roadmap and phases

The roadmap table and the rule that a phase is a decision are in `SKILL.md`; what a 「결과」 carries is in `references/results.md`. Every phase repeats this skeleton:

```
N단계. <제목>
  판정 기준 질문 한 줄         in a callout
  왜 하는가                  tied to what the previous phase found out
  무엇이 바뀌나               a figure, color only on the nodes that change
  핵심 설계와 계약            in the body
  상세 자료                  folded
  실험과 출시 기록            links
  결과                       the conclusion and the metrics the verdict rests on in the open, the full metric table folded
    후속 작업                 a folded table: which phase took each item over
```

- When evaluation conditions and results differ from phase to phase, keep them in the phase. Definitions of shared metrics and the evaluation procedure live in one place, linked from each phase.
- An unknown stays a question. The body says how it affects the design and links to 「열린 질문」.

### Optional sections inside 「설계」

Add one only when there is content for it; do not make content up. All of them sit inside 「설계」, and content that only one design needs sits next to that design.

| Section | Place | Holds |
|---|---|---|
| 「평가」 | inside 「설계」 | offline (dataset, metrics, baseline) and online (experiment design, primary, secondary and guardrail metrics, pass criteria), written separately |
| 「모니터링」 | inside 「설계」 | how we find out that something broke: dashboards, alerts, metrics |
| 「대안과 선택 이유」 | next to the design it concerns | the recommended option and the grounds for it, with team decisions kept apart from the writer's proposals |
| 「위험과 되돌리기」 | inside 「설계」 | what can go wrong and how it is rolled back |
| 「열린 질문」 | inside 「설계」 | questions with no answer yet, the most uncomfortable first |
| 「선례」 | inside 「설계」 | the conclusions applied to this design and the differences, in the body; the detail of each case folded |
| 「자료와 분석」 | last inside 「설계」 | the conclusions the judgment needs, in the body; raw data and calculations folded |
| 「백로그」 | last inside 「설계」 | unsorted notes, all folded |

A risk and an open question both deal with what is not yet certain, so the same item tends to land in both.

| | 「위험」 | 「열린 질문」 |
|---|---|---|
| What | a bad thing that may happen | a question nobody can answer yet |
| Form | a statement and a response | a sentence that ends in a question mark |
| Example | 「모델이 커져 응답이 늦어진다」 | 「두 서비스의 설정값을 어느 쪽에 맞출까?」 |

- "Not measured yet, to be looked at in phase 0" is an open question. The risk entry says what happens if the value turns out bad and how to respond, and links to the question. One topic can need both.
- Open questions come from three places: blanks the user did not answer, missing cases and unclear flows found while writing, and things another team or system has to confirm. List only those whose answer a decision needs, each with how it will be confirmed and the next action.
- Do not fill an optional section by rebuilding a table that exists elsewhere or by writing 「측정 필요」 in every cell. When the goal and the evaluation method are known, keep the evaluation plan even if the current value is `미측정`.

## 「기대 효과」 (optional)

A short view of the expected effect, or the confirmed impact, of the whole document, with links to 「평가」 or to the phases' 「결과」. In frame B, leave it out when the phase results are enough. A document whose evaluation is simple enough to have no 「평가」 may keep its metrics and measuring method here. Either way the detailed criteria and the results have one home.

## 「일정」

Who runs and ships what, and when. It does not repeat the purpose of a phase or the design.

- Frame B: each row links to the phase's text and gives the execution milestone. Split a phase into several rows only when it has several dates. No separate schedule table per phase.
- Frames A and C: link to the rollout step or the feature in the body and give the execution date. The task description and the done condition written there are not repeated.
- With several teams or a phased rollout, write `관련 단계·기능 | 마일스톤 | 담당자 | 목표 날짜 | 선행 의존성`. Add the expected effort when it is needed to judge whether the plan can be carried out. A small change needs only a sentence or a short list.
- If staffing or spare capacity decides whether the plan can be carried out, state that assumption.
- Execution steps such as code freeze, QA, staged rollout and holdout verification go in when needed. A release-readiness condition that is separate from the phase's quality verdict is written only on its milestone.

## 「논의 기록」 (optional)

The discussions held while writing, including those that reached a conclusion, so nobody has to ask "why did we do it this way?" later. A long debate is folded as `주제 | 선택지 | 결정 | 근거`, with the conclusion needed to understand the current design left visible.

## 「관련 링크」 (optional)

The PRD, experiment records, release notes, meeting notes, neighboring teams' specs, outside references. Fill it from the links noted while reading the material.
