# Inferred values and interests

Rules for grading a value that says what a person is interested in, does or is going through: a tag, segment, score or estimated attribute inferred from behaviour history, a declared interest or habit, and the history behind them. The grades, the certainty values, 「법무 확인」 (legal confirmation) and the report fields are defined in `SKILL.md`.

## Input and output

Judge the input and the output of an inference separately.

| | Examples | Verdict |
|---|---|---|
| Input: the behaviour history the inference uses | Ids, counts and times of posts viewed, search terms, groups joined | Not reported |
| Output that states a trait in a sensitive category as the person's | "기독교인" (Christian), "진보 성향" (progressive leaning), "당뇨 관리 중" (managing diabetes) | `SENSITIVE`, `확실` |
| Output that does not name the category but points to the trait through an interest or activity | "교회 모임 활동 회원" (active in church groups), "특정 정당의 글에 반응한 회원" (reacted to one party's posts), "혈당 측정기 구매자" (bought a glucose meter), "탈모 치료 관심" (interested in hair-loss treatment) | `SENSITIVE`, `확인 필요` |

An input gets no row. Still, a member's list that includes items in a sensitive category, such as religious or political groups or hospital posts, shows the trait the output would state once it is joined with the items' names. When the request asks whether keeping, logging or sending such an input is a problem, say this and suggest the smallest form that serves the purpose, such as a count or the list without those items.

## Rules for outputs

- **Whether it is `민감정보` (sensitive information) by law.** When the request asks this, answer it for each value from the categories that `법 제23조` and `시행령 제18조` list: yes (naming the category), no, or the answer it leans to and what that turns on. Add one line that this reads the statute's definitions and is not legal advice. A reported value still follows the "After reporting" column of the grade table in `SKILL.md`, whatever the answer.
- **Not listed in the law, but harmful when known.** An inference whose disclosure could expose the person to discrimination or disadvantage is reported as `SENSITIVE`, `확인 필요`: debt and arrears, financial hardship, divorce and separation, job loss, having been a victim of crime, gender identity. Its `근거 조문` is 「열거된 조문 없음, 보수 기준」 (no listed article; conservative standard).
- **About someone else.** A value that states a sensitive category of another individual, such as a family member, is reported by the same criteria: "부모 간병 중" (caring for a sick parent), "자녀 발달 지연" (child with a developmental delay).
- **Open value set** (free-form values, ids from an external catalogue, one value per category). Read the description or catalogue that defines the values. Range fixed outside the sensitive categories (hobby names, product categories): not reported. Meant to hold sensitive-category values, or range not fixed: reported. Description or catalogue unreadable: step 2 of the order of judgment in `SKILL.md` applies.

## Boundary cases

| Case | Verdict |
|---|---|
| Health-related interest | Lifestyle interests such as exercise, dieting and supplements are not reported; a supplement sold for a body part, such as joints or eye health, is the same. A value pointing to a specific disease, treatment or medication is `SENSITIVE`: `확실` if it says the person has the condition ("당뇨 관리 중"), `확인 필요` if it points there through interest or purchase ("탈모 치료 관심", "정신과 상담 관심") |
| Eating habits | A habit such as vegetarianism is lifestyle: not reported. A value pointing to a religious rule, such as halal or kosher, is `SENSITIVE`, `확인 필요` |
| Pregnancy and preparing for childbirth | `SENSITIVE`, `확인 필요`, even for a value that says "임신 중" (pregnant) outright: whether pregnancy is health information depends on legal interpretation. Parenting stage, such as a child's age band, is not reported |
| Interest or intent given per product category | Not reported: interest in a category does not state a health condition. Once the values or the criteria are narrowed to point at a sensitive category, such as a disease, a religion or sexual orientation, `SENSITIVE`. Check the category list as an open value set, above |
| Hospital and pharmacy history | Behaviour history, such as the list of hospital introduction posts viewed, is not reported. A per-person value that holds or infers a disease, a medical department or medication is `SENSITIVE`. An attribute of the hospital (its departments) is not reported |
| History with religious or political groups | The id list of groups joined is input: not reported. A value built from that history, such as "종교 활동 회원" (active in religious groups), is `SENSITIVE`, `확인 필요` |
| Sentence stored as the evidence for an inference | A sentence that copies behaviour records, such as search terms, post titles, group names or names of businesses contacted, is not reported. If it is set up to copy raw one-to-one chat or private messages, report it as `SKILL.md` says for free text; if it is set up to describe a trait in a sensitive category, report it by the table at the top |
