# Handover stages 3 to 5: masking, classifying, evidence cards

## Stage 3: mask, then batch

- Mask before classifying: keys and tokens, passwords in connection strings, phone numbers, resident registration numbers, card numbers, and e-mail addresses that are not the company's. Write the masked fragments to `clean/` under the same file name and count what was masked.
  - Company e-mail addresses stay, because they identify people. A personal address is masked even when it is the person's own.
  - A fragment's `id` is not masked. It is the key that links cards to fragments.
  - When a source is deleted from `raw/`, delete it from `clean/` too, or it slips into a batch.
- Group the masked fragments by project and source into `batches/<batch>.jsonl`, about 60,000 characters per batch, and list the batches in `batches/manifest.json`.
- Write `projects.json`: per project a one-line description, aliases, and candidate workstream names.
  - Aliases are the other names of the same work: a channel, an issue project, a parent document. Do not settle them by name. Open a few fragments of the batch under that name and check that it is the same work; similar names can be different products.
  - Where one repository holds several products, the product name stands for the project. For someone without a repository, choose one of the channel or parent-document names.
  - A source that spans projects (a team channel, a team document collection, personal notes) is not an alias of one project. Keep it apart and move each card to the right project by its content.
  - Give each project 3 to 7 candidate workstream names, as short noun phrases. Subagents writing cards in parallel then stop naming the same work differently.

## Stage 4: classify each fragment

Every fragment gets one of five classes. Where one fragment mixes work with private content, split it by sentence. The class names, like the card fields below, are values in the files: when the user is told how a fragment was handled, say it in plain words.

| Class | What happens |
|---|---|
| `work` | cards are written |
| `dropped_personal` (private) | dropped; only the count is kept |
| `dropped_sensitive` (HR-sensitive) | dropped; only the count is kept |
| `ambiguous` | set aside for the person to choose |
| `dropped_noise` | dropped; only the count is kept |

`work`, where it is not obvious:

- Setting up work tools is work.
- A worry or complaint that carries a work judgement is work and feeds the `생각과 고민` page: 「이 구조로 가면 유지보수를 못 할 것 같다」, 「이번 범위가 너무 크다」. Carry the problem and the judgement over, not blame on a particular person.
- Activity that shows a role: internal study groups, talks, support for other teams, sitting in on hiring interviews. For interviews keep the fact and the count, and nothing about applicants.

`dropped_personal`:

- Health, hospital visits, family, dating, personal finances, housing, travel, hobbies, shopping, meal appointments.
- Job hunting, résumés, interviews at other companies, plans for after leaving. Records from the last weeks before leaving hold a lot of this.
- Side projects unrelated to the company, a personal blog, personal study. Study meant for immediate use at work is work.
- Threads in chit-chat channels.

`dropped_sensitive`, which is kept out of the document even when it came up in a work context:

- Salary, compensation, review grades, promotion, discipline, the reason for leaving, negotiation.
- Evaluation of an individual colleague, complaints about them, conflict, rumour.
- Another person's health, reason for leave, family circumstances.
- Personal data of customers or users, and information about job applicants.
- Content that is dangerous to write down, such as the attack path of a security incident. Keep 「보안 이슈 대응에 참여했다」 ("took part in handling a security issue") and let the person decide about the detail.

`ambiguous`:

- Work talk mixed with private content that cannot be split by sentence.
- Another person's name together with a judgement of that person's mistake, responsibility or ability. An exchange of design judgement is work: 「A 가 유지보수 때문에 이 구조에 반대했다」. A sentence that blames or rates a person makes the fragment ambiguous: 「A 가 배포를 잘못해서」.
- Work content that came from a private channel or a personal area. It may have been private for a reason.
- Text that does not show whether it is company work or a personal matter.
- A fragment flagged `mine_unclear`. If the person chooses to include it, its card is `actor: me`.

`dropped_noise`:

- Sessions that hold nothing but short prompts without meaning (「계속해」, 「응」), bot notices, fragments with an auto-generated body and a title that says nothing. A short prompt still gets a card when the session title or the context shows what the work was.
- Automated-run sessions that got into a batch (five or more single-prompt sessions in a row, each opened in the same folder within 10 seconds of the one before).
- Auto-generated summary documents whose original records exist elsewhere. Write cards only for content that has no original, with a lower `confidence`.

When a fragment could go either way:

- Unsure whether to drop or keep: `ambiguous`. A private detail that leaks is harder to undo than a work fact that is lost.
- Rewrite card sentences so that no private clue is left: 「병원 다녀와서 오후에 배포했다」 becomes 「오후에 배포했다」.

## Cards

A card is one work fact read from one piece of evidence. A fragment that holds several facts gives several cards. Each batch's cards go to `cards/<batch>.cards.jsonl`.

```json
{"card_id": "issue:1482#1", "fragment_ids": ["issue:1482"], "source": "issue", "project": "예약 확인 메일", "workstream": "재발송 기능", "date": "2026-09-22", "date_end": "2026-09-24", "actor": "me", "kind": "built", "what": "예약 확인 메일을 고객이 직접 다시 받는 기능을 붙였다.", "why": "메일을 못 받았다는 문의가 상담 창구에 몰렸다.", "outcome": "재발송 문의가 주 40건에서 12건으로 줄었다.", "status": "in_progress", "next": "재발송 횟수 제한을 정하는 일이 남았다.", "thinking": "상담원이 대신 보내는 방식과 고객이 직접 받는 방식을 견줬다.", "people": ["홍길동"], "links": ["https://example.com/issues/1482"], "evidence": "원문에서 그대로 옮긴 200자 이하의 한 구간", "confidence": "high"}
```

| Field | Rule |
|---|---|
| `actor` | `me` for what the person wrote, said or was assigned; `team` for what the team or someone else did, also inside the same record. The flags below settle the rest |
| `date`, `date_end` | The fragment's dates that lie inside the period. Not the day an issue was created or a session was opened |
| `kind` | One of `built` (made), `decided` (a decision), `investigated` (research and analysis), `operated` (operations and incident response), `helped` (help given to others, reviews included), `proposed` (a proposal), `blocked` (stuck work), `learned` (something learned) |
| `status` | One of `done`, `in_progress`, `abandoned`, `unknown`. It is `unknown` when the evidence does not say the work is finished. An open issue is `in_progress` even before work has started, so that it reaches the 「진행 중인 일」 table. A cancelled issue is `abandoned` |
| `what`, `why`, `outcome`, `next`, `thinking` | Complete sentences. An empty string when the evidence has nothing. A number in `outcome` is one that stands in the record. `thinking` holds hesitation, alternatives compared and judgements changed later |
| `people` | Names of the people worked with, and no judgement of them |
| `links` | The address of the record. Empty where there is none, as for a session; `card_id` then serves as the reference |
| `evidence` | One continuous passage copied from the record as it stands, 200 characters or fewer. Do not join separate sentences with `...`. Where the evidence is in several places, choose the one most representative place |
| `confidence` | `high` when the record says it directly, `medium` when it was read across several fragments, `low` when interpretation went into it |
| `project`, `workstream` | Chosen from the names and candidates in `projects.json`. Coin a new short noun phrase only when none fits |

| Flag in the fragment's `meta` | Effect on the card |
|---|---|
| `context: true` | `actor: team`, unless the fragment shows that the person wrote it or was assigned it |
| `mine: "<basis>"` | the part the person wrote is `me`; other people's part of the same document is `team` |
| `mine_unclear: true` | class `ambiguous` |
| `private: true` | class `ambiguous`, even when the content is work |
| `ai_summary: true` | `confidence` no higher than `medium` |

Do not leave out anything that falls under what the person's role counts as an achievement or has to hand over (`references/handover-roles.md`).

An ambiguous fragment goes to `cards/<batch>.ambiguous.jsonl`. `reason` says why it is ambiguous, `excerpt` is a quotation of 120 characters or fewer taken after masking, and `card.what` is the card written without the private part.

```json
{"card_id": "messenger:C01#1", "source": "messenger", "reason": "일정 조정 이야기에 개인 병원 일정이 함께 나온다.", "excerpt": "가린 뒤의 120자 이하 인용", "card": {"what": "사적인 부분을 뺀 문장으로 쓴 카드"}}
```

When a batch is fully processed, write `cards/<batch>.stats.json` as the last file.

```json
{"fragments": 14, "work": 7, "cards": 9, "ambiguous": 1, "dropped_personal": 3, "dropped_sensitive": 1, "dropped_noise": 2}
```

- Each fragment has exactly one class, so `work` + `ambiguous` + `dropped_personal` + `dropped_sensitive` + `dropped_noise` equals `fragments`. If it does not, count that batch again.
- A fragment that mixed work with private content and gave a card from its work part counts as `work`. So does a fragment that got no card of its own because another fragment covers the same content: add its id to that card's `fragment_ids`.
- `cards` is the number of cards written.

When handing batches to subagents, keep the batches of one agent under 150,000 characters in total and run at most eight agents at a time. Splitting by size alone scatters one project over several agents: give all batches of a project to one agent, and bundle several small batches for one agent.

## Stage 5: the person chooses among ambiguous fragments

- Collect the ambiguous fragments into `review/ambiguous.md`. Each item starts with `- [ ]` and carries the reason and a short quotation taken after masking.
- With none, go on without asking. Otherwise give the file path and ask the person to change `[ ]` to `[x]` on the items that may go in. The text in the file is not brought into the conversation.
- When the person says they are finished, write the cards of the `[x]` items, and no others, to `review/included.cards.jsonl`. Write the file even when it is empty: its existence is what marks stage 5 as done.
