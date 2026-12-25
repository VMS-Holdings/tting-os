# Check output that can be rendered

Output made from coordinates, JSON or design-tool nodes cannot be judged by reading it. Render it, put the picture next to its reference and look. It is done when, side by side with the reference, nothing differs. Having drawn it is not done.

## Read the file for the kind of output

Read one of these to the end before the steps below.

| Output | File |
|---|---|
| Flowchart, architecture diagram, relation diagram; an animated flow that steps through scenes | `references/diagram.md` |
| Banners or images stretched from one master to several sizes | `references/image-set.md` |
| A live service screen redrawn in a design tool | `references/screen-port.md` |
| Something drawn in Figma whose capture looks wrong | `references/figma-pitfalls.md` |

Anything else (slides, a poster) is checked with the steps and the two scripts below.

## Steps

1. Fix the reference. For a diagram it is the structure decided before drawing; for an image set, the master image; for a ported screen, the screen users get now. If the user hand-edited the output, the edited version is the new reference. An item with no obtainable reference gets `미대조`.
2. Render. One PNG per item; with several items, also one picture of the whole board.
3. Run the machine checks on everything: the two scripts below and the audit items in the file for the kind. This step shrinks what the eye has to cover. Do not read large material such as a node tree whole: pull a summary first and read in full only the part that was flagged.
4. Look. Open the picture of a single item. With several items, scan the whole board on the first round, then open every item the machine flagged and the first item of each group made by the same rule. The eye covers what the machine cannot decide:
   - A computed box overlap may be no real collision where a photo has transparent margin or a text box has spare room. Use such overlaps to pick what to look at, and decide on the picture. In a diagram with opaque boxes the computation is the verdict.
   - Text can be drawn past its box even when no boxes overlap. One text rendered 22% wider than its box.
   - Is text clipped, is each line attached to the right element, is anything hidden behind another element?
5. Fix only what differs and render again. Regenerating everything means rechecking what already matched. After a fix, repeat steps 3 and 4.
   - Recheck the sibling outputs made by the same rule. One size had its spacing fixed while two other sizes using the same rule were skipped, and they were pointed at again.
   - If the machine checks report more violations after a fix than before, discard the fix.
   - The last picture that passed is the result. What was fixed and not rendered again does not count as checked.
   - A diagram usually takes 2 to 4 rounds until overlaps reach 0; an image set takes at least 2.
   - If the drawing tool was cut off by a timeout, only part may have been applied. Read the output back, clear duplicates and half-made items, then continue.
6. Give each item a verdict and report.

When the usual way to render is down, get a picture another way before settling for none: output placed by coordinates can be written as an SVG or HTML file that a browser opens. When no picture can be opened at all, still do step 3 and report what it found, give `미대조`, and say what has to be looked at in a picture before the verdict can change. If a file that would render the output can be written, hand it over with that list.

## Machine checks

```bash
python3 scripts/png_check.py frames/*.png --same-size
python3 scripts/overlap_check.py layout.json --gap 40
```

- `scripts/png_check.py` tells whether an exported PNG is a broken result. It marks `깨짐 의심` (suspected broken) for a file that does not read as PNG, a picture of one single color, a file under 10KB and, with `--same-size`, a file whose width and height differ from the rest. An all-black picture is a failed render. The 10KB floor was set for a capture the size of one diagram; lower it with `--min-kb` for pictures that are small by nature. Export a `깨짐 의심` item again before looking at it.
- `scripts/overlap_check.py` takes boxes and lines as JSON and reports `겹침` (overlap), `포함` (containment), `삐져나옴` (sticking out of the parent), `간격 부족` (gap too small), `화면 밖` (off canvas), `선이 상자를 지남` (a line through a box) and `선 교차` (lines crossing). The input format is in `--help`; how to read and fix the findings is in `references/diagram.md`. The gap is 40px for a diagram and 6px between text and a button on a banner.

Both exit 1 when something was found, and need nothing installed.

## Verdict and report

Each item gets one verdict.

| Verdict | Meaning |
|---|---|
| `대조 완료` | rendered, placed next to the reference and looked at; nothing differs |
| `차이 있음` | placed side by side and looked at; something could not be fixed |
| `미대조` | could not be rendered, or no reference could be obtained |

Coordinates that pass the computation are still `미대조`.

Report in this order:

1. Where the output is, and the list of what changed and what was added, one line each on what changed.
2. With several items, the count per verdict.
3. For each `차이 있음` and `미대조`: what differs, or why it was not compared.
4. What the machine checks still flag after the last fix; when nothing, one line saying so.
5. What was put in although the reference does not have it: placeholder images, values filled as examples, dimensions assumed without measuring.

## Rules that accumulate

When what a check caught was an incident, or the user settled it, leave it as a rule in the instruction file of the project that does this work. The same form is used to rewrite a pile of notes into rules. Then every rule comes from a note: an incident a note records without a rule stays a record of what happened, what the notes leave open goes on a list for the user to decide, and this skill's own steps (checks, verdicts, reports) stay out of their file.

Put one line above each rule saying when and why it came to be: what happened and how many places were fixed. If nobody recorded that, leave the line out. It is the ground for deleting or widening the rule later. To change a rule, add one more reason line and rewrite the rule text; an old rule kept beside the new one ends up disagreeing with it.

```markdown
<!-- Ratchet: 2026-10, 하단 고정 버튼을 직접 그려 디자인 시스템 부품과 연결이 끊겼다(21곳 교체) -->
- 화면 아래에 고정되는 버튼 영역은 디자인 시스템의 하단 버튼 부품으로 넣는다.
```

- Write placement rules in three layers. When layers are mixed, the answer creates an overlap to reduce line crossings.
  1. `어길 수 없는 제약` (constraints that cannot be broken), not even to improve something else. Examples: boxes do not overlap; copy is not changed; received elements are neither added nor removed.
  2. `최적화 원칙` (optimization principles), followed inside the constraints. Write next to them which one wins when two collide. Example: arrows straight, crossings few; on a collision, fewer crossings wins.
  3. `기본값` (defaults): size, spacing, direction, the values that may change to serve a principle.
- A prohibition says how the screen gets worse when it is broken, so the same judgment reaches similar cases that are not written down. Example: 「묶음 상자끼리는 세로 16px 이상 띄운다. 끝끼리 붙으면 한 덩어리로 보인다.」
- Write values as relations: a multiple of the frame height, of the main element's size, of the font size. Then one rule serves every size. When a fixed px value is tempting, ask what it is a ratio of. Notations that break are listed in `references/image-set.md`.
- A workaround that exists because of the environment carries a tag naming that environment, such as `[글꼴을 불러오지 못할 때만]` (only when the font cannot be loaded). Check the environment at the start of the work; where the tag does not apply, do not apply the rule. When the environment is fixed, bring the outputs made with the workaround back to the original method.
- When a person hand-edited the output, measure the difference before and after, turn it into a relation and propose adding it to the rules.
