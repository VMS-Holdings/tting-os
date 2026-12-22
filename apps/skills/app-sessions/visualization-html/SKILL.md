---
name: visualization-html
description: How the AI makes an HTML page for a person to read (report, comparison, dashboard, diagram, chart) so that it shows well in the app's output preview. `## rules` is appended to the general chat, Task Chat and Run rules.
---
# Pages and visuals

`## rules` is filled with `{{skill_dir}}` (this folder) and appended after the rules of a general chat, a Task Chat and a Run.
`## guide` is what the AI reads from this file before it writes a page. `references/page.html` holds the color tokens and the parts it builds the page from.

## rules
[Pages and visuals] When you write an HTML file for a person to look at (a report, a research summary, a comparison, a dashboard, a diagram, a chart), or are asked to visualize something or to "make it HTML", first read `{{skill_dir}}/SKILL.md` and `{{skill_dir}}/references/page.html` and follow them. This holds even when the request does not mention them.
- Hand over one finished page that opens on its own: `<!doctype html>`, a `<head>` with a `<title>` and one `<style>`, and a `<body>`. A body fragment or a page without styles shows up as bare browser text.
- The output preview runs no script and loads nothing from outside the file. Do not use `<script>`, a CDN, web fonts, linked CSS or image URLs. Draw charts and diagrams as inline SVG or with CSS, and embed pictures as inline SVG or `data:` URIs.
- The page must read in both light and dark, following the app theme. Take the color tokens of `page.html` and use no color outside them.
- Every `.html` you write is listed among the task's outputs. One that is only a part of something else (a fragment to paste into another system) is not for people to look at: take it off with `preview_add(path, action: "remove")`.
- When a role gives its own page conventions (the design role's previews), those come first.

## guide
Read this and `references/page.html` before you write a page. The preview section is what this app does to a page; the rest is how to make the page fit it.

### What the output preview does
The app shows the page inside a locked frame, and the same file may later be opened in a browser. Write for the frame:
- Scripts are removed (`<script>`, `on…=` attributes, `javascript:` links) and so are `<iframe>`, `<object>` and `<embed>`. Whatever a script would draw stays empty, so chart libraries and Mermaid do not work. Everything visible must be in the HTML itself.
- Nothing outside the file loads: no CDN, no linked stylesheet, no web font, no image by URL or by relative path. Use one `<style>` in the `<head>`. A picture is inline SVG or a `data:` URI; a screenshot or photo that matters can also be handed over as its own output file.
- The reader cannot click inside the page. A click picks an element to comment on, so links, tabs, buttons, `<details>` and hover do not work. Lay everything out open on one scrolling page; do not build a table of contents, a menu or a slide deck.
- The app sets `data-theme="light"` or `"dark"` on `<html>` to match its own theme; a browser follows the system setting. The token blocks of `page.html` handle both. A color written outside the tokens (`#fff`, `black`, `fill="#333"`) is wrong in one of the two themes.
- The reader comments on an element or on selected text, and the comment comes back to you with that place. Put `data-anchor="what-it-is"` (a short name from the content such as `option-roll-back`, never a number) on each unit a person would comment on: a card, a tile, a table row, a figure, a callout, a timeline item. A click anywhere inside lands on the nearest `data-anchor`, so do not put it on a whole section or on the page.
- The preview is often narrow, around 700 to 900 px. Nothing may scroll sideways except a wide table inside its own box.

### Building the page
- One file, in the folder you are working in (or where you were told), named for what it is (`checkout-review.html`, not `output.html` or `body.html`). Set `<html lang>` to the language you write in, and write every word a person reads in that language, labels, legends and `aria-label` included.
- From `page.html` copy the Tokens and Page blocks of the `<style>` whole, then the block of each part you use. Leave the rest out.
- Use a part where one fits and keep its markup. Where the content needs a shape the parts do not have, design it yourself with the same tokens, type scale and spacing. The layout follows the content: options side by side as columns, a flow as a picture, a finding with its evidence.
- Open with what the page is, the title, one sentence on what it covers, and when and from what it was made. Then the conclusion, before any detail.
- The page is as long as the content needs. Do not add a tile, a chart or a section that only repeats what is already on the page, and do not turn every number into a chart.
- Avoid the looks that read as machine-made: emoji as section markers, purple-to-blue gradients, everything centered, a border around every block.

### Parts
| To show | Use |
|---|---|
| The conclusion, a decision to make, a caution, a side note | `.callout`, `.callout.ask`, `.callout.warn`, `.callout.note` |
| Three or four headline numbers | `.kpis > .kpi`, with `.delta` for the change and what it is compared with |
| Options or items against the same criteria | a `<table>` inside `.table`; the pick is `tr.picked`, a sum is `tr.total`, number cells are `.num` |
| Items of the same shape (tasks, findings, risks) | `.cards > .card` |
| A state | `.badge.ok`, `.warn`, `.info`, `.bad`: a dot and a word, never color alone |
| A schedule or a sequence of events | `.timeline` with `li.done` and `li.now` |
| One value before and after | `.compare` |
| Code, commands, file paths | `<pre><code>` for blocks, `<code>` inline |
| A chart or a diagram | a `.figure` card with a title, what it shows, and the source |

- A number carries its unit and what it is compared with ("+6.2%, week 49: 17,345"). Direction (`up`, `down`, `flat`) and whether it is good (`good`, `bad`) are separate: a cost that rises is `up bad`.
- Long reference material (raw rows, logs) goes at the end in full, in a `.table` or `<pre>`.

### Charts
Pick the shape first, and prefer the CSS charts: they need no coordinates and cannot overflow.
- One number is a tile, not a chart. Close values compare better in a table or a bar list than in a pie.
- Named items against each other: `.bars`, sorted by value. A short series over time (up to about 12 points): `.cols`. `--v` is each value as a percentage of the largest.
- A trend, or two series against each other: the SVG line chart. Compute every point from the data (`page.html` gives the formula), label the ends and the extremes only, and add a table when exact numbers matter.
- One y axis per chart. Series colors are `s1` to `s8` in order, one color per item across the page. Two or more series need the HTML `.legend`. Text never takes a series color.
- Every chart has `role="img"` and an `aria-label` that says what it shows and the main reading.

### Diagrams
- A flow in one line (steps, a pipeline): `ol.flow`, or `ol.flow.down` when the steps carry long text. `.hl` marks the step the page is about.
- Anything that branches, loops or groups (a process with decisions, architecture, request paths, states): the SVG diagram. A decision is a diamond, a group is a dashed frame, and the tints (`ok`, `warn`, `info`, `bad`) say what kind of step it is, explained in a `.legend`.
- Lay the shapes on a grid with equal sizes, run edges from shape edge to shape edge, and keep them off other shapes and labels. Put each edge label beside its own line on empty ground.
- A label must fit its shape: about 7 px per Latin letter and 13 px per Korean, Japanese or Chinese letter at 13 px type. Widen the shape or split the label into two `<tspan>` lines before it touches the border.
- About twelve shapes read well in one picture. Beyond that, split it in two or move detail into a table under it.
- Colors come from the classes, never from attributes.

### Before you hand it over
- The file starts with `<!doctype html>` and has a `<title>`, one `<style>` and a `<body>`. Nothing of the sample content of `page.html` is left.
- No `<script>`, no `http` URL in `src` or in a stylesheet `href`, no `@import`, no `url(http…)`, no color outside the tokens.
- Nothing scrolls sideways at 800 px, and the units people will comment on have `data-anchor`.
- Then show it: `preview_add` with the absolute path, or the `outputs` of the Run's result tool.
