# Peer feedback: the result file

One markdown file per colleague. Keep it outside any git repository, in a folder under the user's home, and recommend deleting it once the review is submitted. A question that asks for a grade or a scale gets no field in it.

```markdown
# {기간} 동료 평가 재료: {동료 이름}

수집 현황: 함께한 대화 {N}곳 가운데 {M}곳 읽음 · {후보를 만든 방법과 한계} · 달별 {함께한 수 / 읽은 수}

## 함께한 일

총 {N}개 주제, 대화 {M}곳

### 1. {주제 제목}

기간: {시작 달}~{끝 달}

{어떻게 나눠 일했는지 한 단락. 사용자의 눈으로 본 협업}

{동료}가 한 일
- {한 일이나 짚은 지점} → {결과나 지금 상태} · [{내용 요지 3~8단어}]({링크})

## 일하는 방식에서 자주 보인 모습

### 강점 | {반복해서 보인 행동 한 줄} | 대화 {N}곳 · {첫 달}~{마지막 달}

관련 기준: {회사 기준을 받았고 맞는 것이 있을 때만}

- {달} · {주제 제목} {동료가 한 일} · [대화 보기]({링크})

### 강점 | {한 프로젝트에서 여러 번 보인 행동 한 줄} | 한 프로젝트 · {첫 달}~{마지막 달}

- {달} · {주제 제목} {동료가 한 일} · [대화 보기]({링크})

### 개선점 | {반복해서 보인 행동 한 줄} | 대화 {N}곳 · {첫 달}~{마지막 달}

관련 기준: {회사 기준을 받았고 맞는 것이 있을 때만}

- {달} · {주제 제목} {동료의 행위로 확인된 장면} · [대화 보기]({링크})
```

The file has a collection-status line, then `함께한 일` (shared work) with one numbered `###` section per topic: the span, one paragraph on how the work was divided as the user saw it, and the list of what the colleague did, each item with its result or current state and a link. Then comes `일하는 방식에서 자주 보인 모습` (ways of working seen often) with the cards. The `관련 기준` (related criterion) line exists only when company criteria were given and one fits.

## Filling it in

- A card's heading has three cells, `구분 | 행동 | 횟수` (kind, behaviour, count). The kind is `강점` or `개선점` and nothing else. If the user's review form calls these two fields by other names, write those names.
- The count cell reads `대화 {N}곳 · {첫 달}~{마지막 달}`. When the behaviour was seen inside one month only, it reads like `대화 2곳 · 9월`. A card found in the records from what the user said, and a one-off scene the user asked to keep, read `본인 관찰 · 대화 {N}곳`.
- Scenes of the same conversation stand next to each other. A conversation with several scenes gives more scene lines than there are conversations. The number of scenes and the number of scenes not counted are not written.
- Cards that span several conversations come first, one-project cards after them. A one-project card mixes types, so it has no `관련 기준` line.
- The link text under `함께한 일` states the gist of the content. No amounts, no grades and no names of people other than the colleague go into it.
- Weak scenes, notes on how something was collected, the codes used for judging and internal notes stay out of the result. A section for checking that was left in the template once travelled into the result.

## When no card qualifies

When no behaviour meets the conditions for `개선점` and the user asked for no scene to be included, put in the block below word for word. An empty field reads as "nothing to write" and improvement feedback shrinks. Do not fill it with other scenes seen only once.

```markdown
### 개선점 | 기록에서 반복해서 확인된 행동이 없어요

기록에 없다는 것은 개선점이 없다는 뜻이 아니에요. 기록에는 잘된 일이 주로 남고, 아쉬웠던 순간은 잘 남지 않아요. 아래 질문 가운데 떠오르는 순간이 있으면 한 줄로 말씀해 주세요. 모아 둔 기록에서 그 장면을 찾아 드려요.

- 같은 내용을 다시 요청하거나 진행 상황을 다시 물어본 적이 있었나요?
- 일정이나 결정을 더 일찍 알았다면 좋았을 때가 있었나요?
- 결과물을 받고 나서 맥락이나 기준을 다시 맞춰야 했던 적이 있었나요?
- 의견이 달랐을 때 이유나 대안을 더 듣고 싶었던 적이 있었나요?
- 이 동료가 조금만 다르게 했다면 일이 더 수월했을 장면이 있었나요?
```

When no behaviour meets the conditions for `강점`, put in this block.

```markdown
### 강점 | 기록에서 반복해서 확인된 행동이 없어요

함께 일하면서 "이건 계속해 주면 좋겠다" 싶었던 순간을 떠올려 적어 주세요. 떠오르는 일을 말씀해 주시면 모아 둔 기록에서 그 장면을 찾아 드려요.
```
