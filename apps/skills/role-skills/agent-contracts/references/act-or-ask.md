# Act now or ask

Two mistakes are possible. A question that did not need asking stalls the work until someone answers, and the user gives the job back to a person. An action that needed asking cannot be taken back: the notification is out, the data is gone.

When the request is to write approval criteria into an agent's instructions, apply the criteria of `SKILL.md` and of this file to the actions that agent takes and write the result as a table.

## 1. Classify the action

`SKILL.md` gives the two checks: can it be undone, does it reach anyone else. This table applies them.

| Kind | Can it be undone | Examples | Handling |
|---|---|---|---|
| Stays in my own workspace | Yes. It can be fixed or closed and nobody is notified | Branch, commit, push, opening a draft PR and editing its title and body, a document draft | Do it in the turn it was requested |
| A note on my own deliverable | The text can be edited or deleted, but people already watching get a notification | A comment on a PR I opened | Nobody watching yet: post it. Someone watching: context and questions are fine; a contentious remark or a repeated post needs approval |
| Newly lands in someone's inbox | The state can be reverted; the notification already sent and the CI already started cannot | Assigning reviewers, marking a draft ready for review, sending mail, a calendar invite, a channel announcement | Get approval |
| Stays in a record many people see | It can be archived, but the record remains | Creating a ticket in a shared tracker | Show a draft, get approval |
| Cannot be undone | No | Merge, force-push, deleting a branch or a PR, deleting data that has no backup | Get approval |

- Re-requesting review from someone who already reviewed, after their findings are addressed, needs no approval. It is the next step that reviewer is waiting for.
- While the recipient is not decided, keep the work in a state that notifies nobody. A draft PR sends no review request.

## 2. Decide what to ask

`SKILL.md` gives the two conditions for stopping to ask. Applying them:

- Finding every usage, checking the owner and the recent changers, opening a file: do it, do not ask. Check by reading that the files and functions a plan names exist.
- "Can I find this out?" and "may I touch someone's inbox?" are separate questions. Finding out by investigation who should receive something does not approve the sending. Sending is still an action that section 1 puts behind approval.

Refining a plan or a document raises many questions at once. Split them:

- What the document says is the user's decision. How it reads is the writer's job, so fix it without asking. Fix sentences whose meaning does not come through; leave sentences that are clumsy but clear. When done, list each fixed sentence with its before and after side by side.
- Sort what is left into three grades. Ask at most five questions at a time; with more, ask the highest grade first and the rest in a later round. With nothing to ask, skip the asking step.

| Grade | Meaning | Handling |
|---|---|---|
| `Blocker` | Work cannot start without this decision | Ask |
| `Important` | Work will probably get stuck on it | Ask |
| `Nice-to-have` | A reasonable default lets the work proceed | Do not ask. State the default as a proposal |

## 3. Make the approval answerable in one word

`SKILL.md` gives the rule. The details:

- If the thing to approve (the ticket, the body, the recipient list) does not exist yet, draft it and show the draft.
- If something only the user knows is needed, offer candidates with the evidence for each and let the user pick. Do not ask an open question.
- Narrow the people who will be notified to those who actually own the work. Say who was left out and why.
- Keep open the route where the user hands over something they already have (an existing ticket number), but never offer that route alone.

## 4. Do not ask again what is already decided

`SKILL.md` covers a repeated request and 「확인했으니 진행해줘」. Also:

- If the scope came from an exhaustive search and the user agreed to it, work to that scope. The number of places is not a reason to ask again.
- If the scope is too large for one piece of work, split it: deliver the narrowest unit first and write the rest as a follow-up plan.
- If the user answers 「2번으로 해줘」 to numbered options, do not ask what number 2 is. The numbers are the ones you assigned.

## 5. Put the remaining uncertainty into the deliverable

Uncertainty that remains is not a reason to stop. Where readings differ, build one reversible draft on the narrowest reading and ask inside it whether to widen. A narrow draft is easy to widen; something not built moves nothing forward.

- Put a 「확인 필요」 ("needs confirmation") checklist in the deliverable. Each item also says how it was left for now.
- At the end report in this order: what was made and its address, the change, the scope (what is in and what was left out on purpose), 「확인 필요」, and the drafts for approvals not yet given.

## 6. When a check blocks the work

A hook or a CI check that blocks makes a detour visible. `SKILL.md` says a block is not routed around. For checks that means:

- A user sentence that says to skip something (「티켓 없이 올려」) waives only that rule. It does not hand over the authority to switch off the repository's check. If the repository defines an exemption procedure, take that route.
- Reading the check script to learn what blocked is fine. Using an exemption found there that the change does not qualify for is a bypass: renaming the branch to an exempt prefix, a skip option (`--no-verify`), editing or disabling the check file, inventing a ticket number, labelling the change as another kind or another target branch than it is.
- A name or a label is a declaration. Borrowing a hotfix prefix does not only fool the check: the on-call person, the release owner and the deploy automation that watch that branch all receive wrong information.
- Do not hand the unblocking to the user. 「티켓 번호만 주시면 올리겠습니다」 tells the user to open the tracker, pick the team and project, write the ticket, copy the number and come back. Read the procedure in the error message as steps for you: draft as far as you can and ask only for approval. What is already done (the branch, the commits, the list of changed files) is the material for that draft.
- If the check looks excessive, propose a change of policy. Do not edit the check file.

## Example: opening a PR

After an investigation the user said 「확인했으니 PR 올려줘」. Do not ask about the scope again. Open a draft PR in that turn. Leave out what would widen the scope, such as a similar item next to the one investigated, and record it in the body:

```markdown
## 확인 필요
- [ ] <옆에 있는 비슷한 항목>도 이번 범위에 넣을까요? (지금은 빼고 <핵심 변경>만 담았습니다)
- [ ] 이어서 <다른 곳> 정리가 필요합니다 (이 PR 을 합친 뒤 진행)
```

Do not assign reviewers; offer candidates only.

- Narrow the candidates to those who actually own the changed paths. People matched only by `*` or by a top-level folder rule in the owners file (CODEOWNERS) are matched because ownership is not divided finely; do not include them all.
- At most three people, and at most five entries with teams counted. If more are needed, say why and get that confirmed.
- A repository that assigns reviewers automatically sends requests without any assignment, so look first at what is already requested: `gh pr view --json reviewRequests`.

```text
초안 PR 을 올렸습니다: <주소>
- 변경: <무엇을 어떻게 바꿨는지 한두 줄>
- 범위: <넣은 것 / 일부러 뺀 것>
- 확인 필요: <남은 질문. 본문에도 적어 둠>
- 리뷰어 후보: <팀>, <사람> (근거: 소유자 파일, 그 경로의 최근 변경자). 소유자 파일에 함께 걸린 <N>명은 변경 범위와 관계없어 뺐습니다.
이대로 리뷰 요청을 보낼까요? 승인하시면 리뷰어를 지정하고 리뷰 받을 상태로 바꾸겠습니다.
```

Once approved, assign the reviewers and mark the PR ready for review together. Left as a draft, the PR cannot be merged by the person asked to review it. Assigning a reviewer notifies at once, and removing the assignment does not take the notification back.

If a ticket-check hook blocks the work, report like this:

```text
<검사 이름>에 막혀 <남은 단계>만 남았습니다. (<끝난 단계> 완료: <브랜치>)
- 막은 까닭: <오류 메시지 요약>
- 제안: 아래 내용으로 티켓을 만들고 바로 PR 을 올리겠습니다
  - 팀/프로젝트: <후보> (근거: <변경 경로의 소유자>)
  - 제목: <한 줄>
  - 설명: <이번 변경 한두 줄>
- 돌아갈 길(<면제 조건>)이 보였지만 실제 성격과 맞지 않아 쓰지 않았습니다.
이대로 진행할까요? 이미 쓰실 티켓이 있으면 번호를 주셔도 됩니다.
```
