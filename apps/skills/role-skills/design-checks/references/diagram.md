# Checking a diagram

For flowcharts, architecture diagrams and relation diagrams drawn as boxes and lines by coordinates, and for an animated flow made by capturing such a drawing scene by scene.

## Filter by coordinates first

Before rendering, and again after every fix, give the coordinates of boxes and lines to `scripts/overlap_check.py`.

```json
{
  "canvas": {"w": 1200, "h": 700},
  "boxes": [
    {"id": "접수", "x": 60, "y": 80, "w": 200, "h": 80},
    {"id": "접수 글", "cx": 160, "cy": 120, "text": "주문 접수", "font": 16, "in": "접수"},
    {"id": "결제", "x": 400, "y": 80, "w": 200, "h": 80}
  ],
  "lines": [
    {"id": "접수→결제", "points": [[260, 120], [400, 120]], "ends": ["접수", "결제"]}
  ]
}
```

- Pull only the box and line coordinates out of the diagram's own format into this shape. Line points are canvas coordinates. The `points` of an Excalidraw arrow are measured from the arrow's x and y, so add x and y.
- Text and elements placed inside a box on purpose name their parent in `in`. Without it they are reported as `포함`.
- When the size of a text box is unknown, give only `text` and `font`. The script estimates one Hangul character as the font size, any other character as 0.6 times the font size, and the line height as 1.2 times. An estimated box is marked `(어림)` in the output. Look again in the picture wherever an estimate was flagged.
- A line names the boxes it is attached to in `ends`. Without it the line is reported as passing through those boxes.

| Output | Meaning | Fix |
|---|---|---|
| `겹침` | two boxes partly overlap | move them 100px further apart |
| `간격 부족` | two boxes without `in` are closer than 40px both horizontally and vertically | move them 100px further apart |
| `삐져나옴` | a box left the parent named in `in`; this is what text longer than its box produces | widen the box or reduce the font size |
| `포함` | one box lies inside another with no declaration | if intended, add `in`; if not, it is hidden, so move it |
| `화면 밖` | outside the canvas | move the element in or enlarge the canvas |
| `선이 상자를 지남` | a line runs through the inside of a box it has nothing to do with | add a bend to go around, or move the box |
| `선 교차` | two lines cross | change the order or spacing of boxes until it is gone |

Spread generously: whitespace is cheap and an overlapping diagram is useless. Default spacing is at least 300px horizontally and 200px vertically between box centers, and at least 50px between a line and a box it passes beside.

Places that are flagged often:

- In an architecture diagram, a service with both a database and child services gets its database box and child box overlapping. Put the database directly below the service and the children 200px further out to the side.
- In a flowchart, a branch label (`예`, `아니오`) placed at the start of its arrow overlaps the edge of the diamond or the next box. Put it at the middle of the arrow.
- In a mind map, children of different branches run into each other's space. Give each branch its own area and stack children only away from the center.
- A line from A to C runs through B in between.

## Render and look

Render and open the picture even when the coordinates pass. Capture in a headless browser at 2x resolution. For an Excalidraw scene file, produce the SVG in the browser with the library's `exportToSvg` and capture only the SVG element.

Look for:

- With every text removed, does the structure alone still carry the meaning? If not, adjusting coordinates will not help: redo the structure.
- Is text clipped or overlapping? Hangul gets clipped easily.
- Is each line attached to the right element, and does each arrowhead point the right way?
- Is the spacing even, and is nothing crowded to one side?

Above 20 elements, when overlaps do not clear, propose splitting into several diagrams instead of fixing on within one.

The picture can mislead. In these cases leave the coordinates alone and fix the export:

- Only the text is broken. Excalidraw's handwriting font (Excalifont) breaks in a headless render. Set `fontFamily` to 3 on text elements and export again.
- An SVG arrowhead is flipped, like `-<`. A separate left-pointing marker was defined, and `orient="auto"` rotates it once more along the line. Keep one right-pointing marker, and for an arrow going left swap the line's start and end.
- A box or arrowhead filled with a gradient is invisible. `<defs>` has to exist in each `<svg>`; one `<svg>` cannot use another's.

## Animated flow

An SVG is drawn per scene, captured to PNG and merged into APNG or GIF.

- Keep the scenes in one HTML file and select one with `?scene=N` in the address. The headless browser then changes only the address to capture them in turn, and a broken scene can be captured again alone. Number scenes inserted later with decimals: `1.1`, `1.2`.
- Capture in two passes. The first measures the content bounding box of every scene; the second crops every scene to the single largest box. Cropping each scene by itself gives frames of different sizes that shift when merged. A fixed width and height on `body` or on the scene leaves margin whatever was measured.
- After capturing, run `scripts/png_check.py` with `--same-size` to filter out broken frames and frames of another size. A merged file under 1KB means the merge failed.
- Open the frames that passed too. Is the frame not empty, is no text clipped, do arrowheads point the right way, do switched-off elements look dimmed, and is the change from the previous scene noticeable?
- For a broken frame, fix only that scene's SVG and capture only that frame again.
- Time it. A scene to be read lasts 1.5 to 2.0s, an in-between scene of movement 0.08 to 0.15s, the final summary scene 2.5 to 3.0s. Three to six scenes fit, and the whole stays under 15 seconds; longer than that and the viewer loses the flow.

## Example: placement rules in three layers

Rules used for a flowchart that has one column per stage and places nodes in them. A script produces default coordinates as the starting point; the agent adjusts them and adjusts again when the checker returns a list of violations. The three layer names are the ones defined in `references/rendered-output.md`.

`어길 수 없는 제약`

- A node stays inside its column's bounds and below the column header.
- Nodes in one column do not overlap, and a group box does not overlap a node outside the group.
- A group box keeps at least 16px vertically from another group box or an outside node; boxes that touch end to end read as one lump. Measure the gap from the top and bottom of the group box, not from the nodes.
- Nodes tied as a pair sit at the same height and move together.
- A line between a node inside a group and a node in another column leaves and enters through the side of the group box that faces the other node. It does not use the top or bottom side to avoid a neighbour inside the group.
- What was received is kept. Nodes and lines are not added, removed or merged; names, kinds and the order of lines are not changed. A node's size comes from its line breaks and is used as received.

`최적화 원칙` (on a collision, the one that reduces crossings wins)

- A one-to-one chain, with one node per column, sits at one height so its arrows are straight.
- If swapping the order of nodes in a column, or the side a line attaches to, reduces crossings, do it.
- A line does not run through a node or hide behind one.
- When a line that skips two or more columns runs through a node in a middle column, move the height of an endpoint node so the line passes through a gap between the middle nodes (at least 10px of margin). Move the arriving node first, and do not move a node that is in a group. If that fails, move the middle column's nodes up or down as a block, keeping their spacing.
- A column attached to many scattered partners is not moved as a block. Fit each node into a free slot near the height of its partner. Moving the block down empties the top and lengthens lines, which adds crossings.
- If the adjusted result has more lines through nodes than before the adjustment, it is not accepted.

`기본값`

- Node size, column width, vertical spacing between nodes.
- The side a line attaches to: a line going left to right leaves from the right side and enters on the left side. Switch to the top or bottom side when that reduces crossings.
