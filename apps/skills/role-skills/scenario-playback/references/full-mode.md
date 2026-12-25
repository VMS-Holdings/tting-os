# Full mode: screens that match the real product

For a page made in `full` mode. Reviewers will hold it next to the real screens, so every screen is carried over from the implementation or the design mock instead of approximated, and every screen says what it was drawn from.

## The screen table

Show it in the same message as the scenario table, before writing data. Columns: `화면 · 근거(구현 파일이나 시안) · 구역의 순서와 조건 · 문구의 출처 · 실물을 확인할 방법` (screen, evidence: implementation file or design mock, order of the sections and their conditions, where the copy comes from, how the real screen can be checked).

## Matching the screens

The keys named here belong to a screen in the data file, except `sourceBase`, which is top-level.

1. Fix what you match against: the commit of the implementation or the version of the design mock. For code, put the address pinned to that commit in `sourceBase`, e.g. `"https://example.com/repo/blob/3f2a91c/"`. A `source` written as a file path (`src/Cancel.tsx#L20-L48`) is then linked to it.
2. Read the implementation in the order it draws the screen: page, section, card. Take down which components are used and their shape, what is shown or hidden on which condition, how often things repeat and in what order, and the copy. Copy is carried over exactly as it stands in the translation file or the response example.
3. Rebuild the screen from parts and write `source` on every screen: what it was drawn from.
4. Open the real screen in the same state and check it. Write where and when in `captured`, e.g. `"시험 서버 12월 20일"`. A screen that cannot be opened stays `estimated: true`; once it has been checked, remove `estimated`.
5. After the build, put the page and the real screen side by side and compare screen by screen: order of the sections, copy, kind and shape of the parts, font size and weight, color, spacing, icons, conditional display. Fix what differs. Leave what a mockup cannot follow, such as real photos and fonts.

Some things come out right only when read from the implementation and wrong when guessed: whether a notice is a box with a background or one line of text, or whether the input field of a search that corrected the query keeps the corrected word or the one first typed. A screen without an implementation file of its own, such as a loading screen, takes the location of the loading component as its `source`, or stays `estimated`. A screen with nothing to draw from (no implementation, design mock or capture) is not filled in by guessing: draw only what the evidence gives, such as the values the rules name, and leave it `estimated`. Next to the real screen, an invented layout misleads more than a bare one.

## What the page shows

- Under the phone: the screen's `label`, its `source`, and 「확인」 with the `captured` text.
- On the phone of an `estimated` screen: the badge 「추정 화면」.
- At the bottom, the table 「화면 근거」 with the columns 「화면」, 「무엇을 보고 그렸나」, 「확인」. A screen with neither `captured` nor `estimated` shows 「없음」 under 「확인」.
