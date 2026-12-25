# Peer feedback: recording scenes

While reading a conversation, fill the five fields below for every post the colleague wrote. Sentences alone word the same behaviour differently each time, and the grouping then changes from run to run: 73 recorded behaviours once had 73 different wordings. So every scene carries a fixed type code beside its sentence. The codes serve grouping and counting only. They appear neither on screen nor in the result.

| Field | What goes in |
|---|---|
| `behavior` | What the colleague did, short, without evaluative words. Example: 「요청 전에 현황을 정리해 공유」. Empty when there is no behaviour to record |
| `behavior_type` | One K code from the table below, when `behavior` is filled |
| `outcome` | One sentence on how a deliverable or a decision came out differently because of the behaviour. Only when the record of the same conversation confirms it |
| `friction` | A scene that is a candidate for `개선점`. Only a fact confirmed by what the colleague did |
| `friction_type` | One C code from the table below, when `friction` is filled |

With each scene, note the date, the link, the topic name and whether the conversation was read only in part. All five fields hold facts from inside the conversations read. That a scene is missing is not recorded as a shortcoming. The text of the colleague's posts is not copied into a file.

## What counts as an `outcome`

These three and nothing else.

1. The record shows that a deliverable was changed as the colleague proposed or pointed out: the one who changed it said so, or the changed result was shared.
2. A decision was made or changed on the basis of the colleague's view or material. This includes a schedule, plan or draft of the colleague's that the one who decides confirmed and that was used as it stood. One person answering that it looks good is not enough.
3. The colleague found, ahead of time, an error or omission that nobody would have known about had they not raised it.

Not an `outcome`:

- The discussion merely went on. The next step merely went ahead. Someone else merely carried on in the same way.
- There are only thanks or emoji reactions.
- There is only an answer such as 「검토해 볼게요」 or 「반영할게요」, and no record that it was applied.
- The colleague answered what was asked, or did a requested check, hand-over or task as requested.
- A correction at the level of typos or spacing was applied.
- The colleague announced or recalled a deadline or schedule and things went to that schedule. Announcing a deadline time was once accepted as "prevented a problem", and weak evidence ended up on a card.
- Someone else made the same proposal earlier in the same conversation.
- It is a matter of progress or operations that ends that same day.

One decision is credited to the one post that led to it most directly. It is not repeated as the `outcome` of several posts.

## Where `friction` ends

Record it only when what the colleague did confirms it. Write what happened and not a verdict: not 「늦었어요」 but 「알려 준 날짜보다 늦어져 마감일 당일에 제출됨」. Do not guess at a cause or an intent.

Not recorded:

- Corrections of typos, wording or formatting. Something fixed on the spot when it was pointed out. Something the colleague corrected by themselves.
- A delay of about a day that was dealt with inside that conversation and left no effect afterwards.
- Work that was late when the record does not show whether what the colleague did was the cause.
- A change of order that both sides agreed to.
- An error in a deliverable that someone else fixed is recorded only when the record confirms what followed from it: rework, a delayed schedule, wrong guidance given.

## Behaviour types

| Code | Strength side |
|---|---|
| `K1` | Raised a problem or started the work before being asked |
| `K2` | Set out the tasks, the order or the schedule and shared it first |
| `K3` | Brought up an inconvenience outside their own duties, or a problem as end users would meet it |
| `K4` | Looked at a document or screen someone else made and pointed out what was off, with a proposed fix |
| `K5` | Put forward a dissenting view or an alternative, with grounds |
| `K6` | Moved straight to execution after a decision |
| `K7` | Produced a draft, mock-up or deliverable outside their own role |
| `K8` | Asked or looked into something first-hand and brought back what they found, in order |
| `K9` | Widened the work with a new tool or automation |
| `K10` | Tried something small first and then adjusted |
| `K0` | Behaviour worth seeing again that fits no type |

| Code | To-improve side |
|---|---|
| `C1` | Went ahead only after several requests |
| `C2` | Later than the date they had announced |
| `C3` | A problem they knew about was shared late and surfaced afterwards |
| `C4` | After a decision, the same discussion was repeated or the execution diverged |
| `C5` | A gap between roles that someone else filled |
| `C6` | Someone else fixed an error in the deliverable, and rework or delay followed |
| `C7` | Repeated manual work stretched the schedule |
| `C0` | Fits no type |

When the company's review criteria were given, pair every type with its nearest criterion before reading. The card carries that criterion. When reading is handed to a subagent, pass these tables on unchanged.

## Classifications that wavered

These are cases in which the same post got a different code on each reading.

- Carried out the work they held and reported it done: `K6`. A routine progress report that is not the execution of a decision: leave `behavior` empty.
- Made and shared a draft, wording or plan before being asked: `K1` when it lies inside their role, `K7` when the deliverable lies outside it.
- Set out what is to be done, the schedule or the order and announced it: `K2`. A report of work already finished is not `K2`.
- Gathered figures or material and brought them in order: `K8`. With a proposal attached it is still `K8` when the material they gathered is the core, and `K5` when the core is a dissent from, or an alternative to, another view.
- Pointed out a problem in a document, screen or form someone else made, with a proposed fix: `K4`. If it is a problem end users would run into: `K3`.
- Only asked a question, or did a check that was requested: leave `behavior` empty.
- Proposed a trivial correction such as a typo or spacing: leave `behavior` empty. A proposed fix that changes the meaning or the structure of the wording is `K4`.
- A post that spans two types gets the one of its core content. When that is hard to settle, use the code that stands higher in the table.
- Empty and `K0` are different. Empty means there is no behaviour to record: a short answer to a question that was asked, a follow-up done on the agreed schedule. `K0` means behaviour worth seeing again for which the table has no type.
- `K0` scenes, and likewise `C0` scenes, are grouped only when their sentences describe practically the same behaviour, and are then counted by the same thresholds. Different codes are not merged into one card.
