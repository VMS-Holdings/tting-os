# Checking an image set made in several sizes

For a set stretched from one master image into square, landscape, strip-banner and other sizes, made by duplicating a frame in a design tool and resizing it.

## The reference

- The master is the reference. A derived frame inherits relations (ratios, multiples) from the master, not its coordinates.
- A frame the user edited by hand is the new reference, whether it is the master or a derived frame. Of two frames with the same size, the later one probably holds the latest intent: measure and compare both, and ask if unsure.
- The user may change the master while you make the set group by group. Read the master again between groups. If it changed, ask which one is the reference and remake everything; do not leave a set that is half in the new shape.
- Fix an existing frame in place. A new frame of the same size makes it impossible to tell which is current.
- Copy is not changed by a single character. When a line overflows, reduce the font size to fit the set number of lines, and do not break in the middle of a word.

## Write values as relations

Notations that break when the size changes, and what replaces them. Each was changed after it really broke.

| Written like this | It breaks like this | Write this |
|---|---|---|
| each element's y fixed as a ratio of the frame height | an earlier element changes volume and covers the next: on a flat size a three-line title covered the description below | a chain: the next element's y = the bottom of the previous element + a gap |
| the gap between grouped elements in proportion to the frame height | on a tall size the later element looks detached | gap = a multiple of the previous element's height |
| each subject fixed at its own y ratio | one of them floats in the air | the bottoms of all subjects on one baseline |
| two subjects facing each other, each anchored from its own corner | they collide in a narrow frame | inherit the two inner end points that face each other as ratios of the frame width |
| the depth by which a subject tucks behind the button in proportion to the frame height | on a small size the subject sinks completely | depth = a multiple of the subject's height |
| scale fitted to the frame width | on a very tall size everything gets small | fit to the frame height |
| layers cut differently from one scene (background, cut-out person) fitted separately | what interlocks in the scene comes apart, such as a sofa sitting on the floor | group them as one scene with the same scale and the same shift |

The gap in a chain has a floor: the gap between a title and the text below it is not narrower than the title's own line gap, about 0.42 times the title font size.

## Stage 1: geometry audit, every frame

Send a script to the design tool that reads the coordinates and sizes of the elements in every frame, and count the items below. Feed the coordinates to `scripts/overlap_check.py` with `--gap 6` to see overlaps and gaps together: leave the background out, and give `"bleed": true` to a photo that is meant to run past the frame. A `겹침` between a photo and text only selects frames to look at in stage 2.

- Are there two or more frames of the same size?
- Is the copy identical to the master, character for character? Is any frame missing copy?
- Does each element keep the master's aspect ratio? An element more than 1% off is cloned again from the master, not repaired by coordinates. A distorted box cannot be restored, and gaps computed from it lead to the next accident, where a neighbour digs in.
- Is the logo there, at least 14px high? For an image that will be saved as JPEG a small logo smears, so at least 24px.
- Is text at least 16pt, even on the smallest strip banner? Do not drop copy to reach this value: missing copy is worse.
- Is the gap between the title and the text below at least 0.42 times the title font size?
- Is the action button there, on a layer above the person photo?
- Is there at least 6px between text and the button block? If not, break the copy into two lines.
- Does the content inside a cloned component fit its outer box?
- For text whose font was replaced: did the number of lines change, or the width by more than 3%? If so, capture it and look again.
- Do a text box and an image box overlap by more than 30%? If so, mark `캡처 요망` (capture needed) and leave the verdict to stage 2.

Where an audit script goes wrong:

- Finding an element's role (title, logo, button) by layer name or order fails. Tell roles apart by type, size, position and fill. One run that went by child order took an arrow block for the person and enlarged it.
- Filter out hidden nodes before assigning roles. The box of a hidden subtitle was once picked as the title.
- Measure the position of text and its gaps by the bounds actually rendered (Figma's `absoluteRenderBounds`), not by the text box. Stacking by boxes makes the rendered text overlap. Right after creation this value can be empty, so decide what to use then.
- Center vertically by the rendered bounds too. Text centered by its box came out with 15.8 above and 26.9 below.
- The `fontSize` of text with mixed sizes is not a number. Read the size of the first character separately.

If elements were distorted or text vanished after a resize in Figma, see `references/figma-pitfalls.md`.

## Stage 2: look, at flagged frames and the first frame of each group

- In a frame marked `캡처 요망`, see whether the strokes of the text and the person in the photo really collide. A box overlap is often absorbed by empty margin in the photo. If the master allows a box overlap, allow it in the derived frames: widening the gap to remove it shrinks the photo.
- A halfway overlap is the worst. When the edge of the person just touches the text, end either fully apart or clearly overlapping. A clear overlap is fine where the covered part is one flat color with little detail.
- Is a face cut off? Almost touching the frame edge counts too: look at the distance between the face box and the edge. Does any text sit on top of a person's head?
- Is there empty margin beside the place where a photo is cut? The edge of the frame has to be the cut itself. Do not mask the photo: lay the original so it runs past the frame and let the frame cut it, and put its lower part on a layer below the button so the button cuts it.
- Is a complete decorative figure on the side the person looks toward cut off?
- Does the logo sink into the background? Switch to the white logo; if it is still weak, put a faint shadow behind it.

## Rounds

1. Above 30 sizes, group them by similar ratio (portrait, square, large and small landscape, strip, very small). Capture and check the first frame of each group, then make the rest in one go.
2. When all are made, run stage 1 on every frame, capture the whole board as one picture and scan it.
3. Fix the flagged frames and capture them one by one. Repeat until every size is judged clean.

When the user is going to touch up frames by hand, recommend one representative per group: usually one large landscape, one strip and one square. The edited frame becomes that group's new master.

Try loading anything that depends on the environment, such as a font, at the start of the work. If it loads, fix alignment and line breaks directly. If not, use the workaround rules tagged for that environment. When the font becomes available later, judge the frames made with the workaround by the rules again; do not change them all to one shape just because it now loads.
