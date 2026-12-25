# Write a design guide an agent can follow

A brand guide written for people says 「절제된 느낌」 ("a restrained feel") or 「브랜드색을 적절히」 ("use the brand color appropriately"), and an agent cannot follow that. A guide an agent follows spells out the order to keep when demands collide, the names it may use and the shapes it may not make. This file makes you fill those slots. Colors, fonts and spacing are the values the user gave; you do not choose them.

## Steps

1. Copy `references/guide-template.md` and fill every `<...>` slot. A brand value (a color, a font, a spacing value, where an asset is) comes from the user or their CSS: do not invent one; ask, and if no answer comes write 「정해지지 않음」 ("not decided") in it. How the values are used (where the brand color goes, where a value that depends on the data goes, what the output does for its reader, what carries the brand) is what the guide is for: write it from the user's notes and the failures they reported, and tell the user which of these you chose. Delete the sections for kinds of output the guide does not cover, such as charts or calculators, and the template's lines that do not fit this output.
2. Sharpen each slot with the notes below.
3. Test the guide: have one artifact made from it and check that artifact.

A guide that already exists and that agents keep breaking goes through the same steps. Each failure the user reports points at a slot that is empty or vague, and that slot is what gets rewritten. The outputs the user disliked are the material for the forbidden list and the priority order.

To keep the guide as a skill, put this on top:

```markdown
---
name: <브랜드>-design
description: <브랜드> 의 <결과물 종류> 를 만들거나 크게 고친다. <이 가이드가 필요한 조건> 에 쓴다. <다루지 않는 일> 에는 쓰지 않는다.
---
```

## How to write each slot

The template holds a default sentence for every slot. These notes say why the slot exists and what to decide when filling it. Headings name the template's section.

### `우선순위` (priority)

Number the order to keep when demands collide. Without it an agent rounds a figure to look better, or lays a new theme over an existing system. The template's default order is facts and formulas, the existing system, the reader's understanding, the brand, polish: brand expression comes after facts and after the existing system. Fill the fourth line with what this brand uses to show its identity.

### What to ask (the paragraph under the priority list)

Narrow asking to the items whose meaning changes with the answer, and keep from the template's list only the ones that apply to this kind of output. For anything else that is unknown, the guide tells the agent to leave it out or state the limit, not to guess.

### `기존 프로젝트와 함께 쓸 때` (with an existing project)

Narrow the cases where the guide's bundled CSS is used. If the project already has a design system, brand tokens or shared components, the agent follows those and makes no separate theme. The bundled CSS is the fallback for standalone HTML and for a project with no base.

### `전달 방법` (delivery)

HTML made by an agent often opens as bare text on the receiver's computer, because the CSS is not found there. So HTML handed over as one file carries the whole CSS inside `<style data-<prefix>>` in `<head>`. The marker lets the guide's CSS be told apart from CSS the page wrote. Fill in the prefix and the list of outside resources that may be loaded.

### Roles and tokens (`글꼴과 문체`, `색`, `면과 밀도`, `로고`)

Write each value with its role and with where it is not used. Not just 「브랜드색은 `--<접두어>-brand`」, but also 「기본 강조에 쓴다. 흰 바탕의 작은 글자와 카드 전체의 바탕에는 쓰지 않는다」.

- Two rules that pull against each other, such as 「한 곳에만 쓰지 말라」 ("not in one place only") next to 「모든 요소에 바르지 말라」 ("not on every element"), leave the agent with no measure. List the roles that use the value, or give a count.
- Say whether the default theme is light or dark and whether it follows the system setting.
- One font per role: which elements use it, and what the other elements use.
- For the logo, where the asset is, and what stands in when there is none.

### `쓸 수 있는 이름` (names that may be used)

With `stat-detail` available, an agent still invents a plausible `stat-note`. An invented name gets no style and raises no error.

- Extract the public class and variable names from the CSS and list all of them by group. The names in the template only show the positions; replace them with the real names.
- Show the correct nesting of child names that are easy to confuse as one block of example HTML.
- Open `<prefix>-custom-*` names for page-specific layouts the list cannot express. With no way out, an agent solves it by overriding a public class.
- Give a place for values that depend on the data. For a bar length: `style="--<prefix>-value: 72%"`.

### `자료를 그림으로 옮길 때` (turning data into a picture)

This slot stops an agent from drawing a bar chart because values exist. The template's table starts from the nature of the data (size, change over time, share, range, process, qualitative alternatives) and picks the visual variable. Delete the section if the guide does not cover charts.

### Forbidden list (`기본값처럼 쓰지 않을 모양`)

Name the shapes a model produces by default. 「과한 장식 금지」 ("no excessive decoration") filters nothing; 「가운데 정렬한 큰 제목 뒤의 카드 격자」 ("a card grid after a big centered title") does. Add to the template's list the shapes seen in the outputs the user disliked, and take out the shapes this brand really uses.

- Do not repeat here a rule that another slot already states.
- Write the opposite boundary in one sentence. With prohibitions alone, an agent retreats to a dry frame of black, white, thin lines and wide margins. Say where this brand's character comes from.

### `검수` (review)

Number the review questions and put the instruction 「이 순서로 가장 큰 문제 하나를 고치고 다시 본다」 ("in this order, fix the single biggest problem and look again") directly above the list; apart from the list it is unclear what the order refers to. Keep the line about moving a single-file HTML into an empty folder, without the skill folder and the CSS file, and opening it there. In the place where it was made, the skill folder's CSS is found and nothing looks missing.

## Split a long guide

What is read every time stays in the body: priority, delivery, usable names, the forbidden list. Rules per kind of output (tables, charts, calculators) go into one `references/` file each, and the CSS and logo into `assets/`.

## Test the guide

Give an agent the guide alone and one real task, take the HTML it makes, and check that file.

```bash
python3 scripts/check_artifact.py <artifact.html> --prefix <prefix>- --css <the guide's CSS> --allow <allowed host>
```

`--allow` can be repeated. The script exits 1 when a `고칠 것` exists.

| Rule id | What it found | Guide slot to look at first |
|---|---|---|
| `css-altered`, `css-missing` | the CSS is not embedded whole, or a comment or placeholder stands in for it | delivery |
| `dead-path` | a path that exists only on the maker's computer, or a file that is not there | delivery |
| `outside-resource` | a resource from a host outside the allow list | delivery |
| `unknown-class`, `unknown-var` | a `<prefix>-` class that is not in the CSS; a variable never defined (`볼 것` when it has a fallback value) | usable names, or the missing `custom-*` way out |
| `override` | page CSS restyles a public class, or redefines a public variable (`볼 것`) | usable names |
| `bundle-file` (`볼 것`) | a local file that has to travel with the HTML | delivery |

- When something is flagged, find the guide slot that was empty or vague before fixing the artifact.
- The script does not see composition, hierarchy or the shapes on the forbidden list. Render the artifact and go through the guide's review order.
- If the artifact is not HTML, or the script cannot be run, compare the names the artifact uses with the guide's name list by hand.
- When the guide ships with CSS, the script may be copied into the guide's `scripts/` so that its review section runs it on every artifact.
