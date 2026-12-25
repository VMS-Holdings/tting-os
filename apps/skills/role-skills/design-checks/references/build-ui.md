# Build or fix UI that you cannot see

Use this when you write or change a screen, a component or UI text in code, and when a designer pointed at something on one.

An agent has not seen the mockup, the rendered screen or the neighbouring screens, draws one frozen frame, and does not know what the reader already knows. So it fills every undecided value with the most common shape and solves problems by adding elements. The steps below make you borrow values from where they are already decided, and measure and count what a person would check by eye.

## 1. Write the problem in one sentence and classify the request

Write who, on which screen, is trying to do what, and what fails. If the request names a solution ("토스트 달아줘"), rewrite it as the problem that solution is meant to solve. Also write the one primary task the user has to finish on that screen.

| Kind | Test | Step 3 |
|---|---|---|
| New feature | makes a screen or flow that did not exist | yes |
| UX change | changes the flow or structure of an existing screen | yes |
| Visual change | the flow stays; hierarchy, placement or values change | yes if the layout is open; if only values are corrected, write just the four lines of step 3 |
| Small fix | a few words or values | skip |

Between two kinds, take the one with more to decide. Ask the user at most three questions, each with options to pick from, and only where the answer changes the plan.

## 2. Read where the values come from

Take values from the mockup, then the product's design system, then neighbouring screens. Use the fallback steps in `references/build-rules.md` (section 1) only when all three are missing.

- Mockup: read size, weight, spacing and radius of each element as numbers and write them down before implementing. Whether a hierarchy comes from size or from weight cannot be guessed.
- Design system: find the component and the tokens for each element you will make.
- Neighbouring screens: count in their code how often each spacing, font size and component name is used, and follow the most used. A value that appears once somewhere in the service code is not a reference.
- Changing an existing screen: look at its current shape first (code or screenshot) and put it next to the new shape. When you redraw the current shape, do not blank a special state with a gray box: read the condition in the code and draw that state as it is.
- Labels: list every tab, button, section name and empty-state title in a table with two columns, 「레이블」 (label) and 「출처」 (source). A source is a neighbouring screen, or a shipped product's screen, that uses the same word in the same place. A label without a source is an invented word: find a source or ask.

## 3. Compare two small mockups with different structures, drawn with real content

Read `references/composition.md` first.

- Make two options with the same content and the same width that differ in the order of information, the way things are compared, or the position of the primary action. Changing only color or font, or renaming the same layout, is not a second option. A written list of directions does not replace a mockup.
- To use another product as evidence, open two or three shipped screens that answered the same problem differently. For each write one line under 「푼 문제」 (problem it solved), 「통하는 까닭」 (why it works), 「우리와 다른 조건」 (where our conditions differ) and 「가져올 결정」 (the decision to take). A screen you did not open is not evidence. If you found none, say so.
- Write four lines: `풀 문제` (the problem), `고른 안` (the option chosen), `고르면서 잃는 것` (what the choice gives up), `화면에서 크게 달라지는 것` (what changes most on screen). Add the option you recommend and why.
- If the user's next message neither picks an option nor edits the four lines, draw the recommended one. In a run with no conversation, carry the recommended one to the end. Either way the four lines and both mockups are shown at handoff.

## 4. Build the remaining states with the chosen layout

Follow `references/build-rules.md`. Keep the information order, the type roles, the surfaces and the button kinds decided for the core area in every other state: quality usually drops from the second state on, and controls are left in the browser's default look. Ask the seven removal questions (section 6 of that file) once before drawing and once after.

## 5. Let the script catch what reading can catch

```bash
python3 scripts/static_check.py <screen file> [<its CSS>] [--accent=<accent color value or variable name>]
```

It reads HTML, CSS, JSX and TSX as text and follows stylesheets an HTML file links by relative path. Raw values in visible text and accent-filled surfaces are counted in HTML files only. `--json` prints the findings as JSON. It exits 1 when a `고칠 것` exists.

| Level | Rule ids and what they count |
|---|---|
| `고칠 것` (fix) | browser-default controls: `native-date` (date and time inputs), `native-select`, `native-toggle` (checkbox, radio), `native-button` (a button with no class and no `button` rule), `native-dialog` (`alert`, `confirm`, `prompt`) |
| | something clickable with no style for the state: `no-hover`, `no-active`, `no-focus`, `outline-removed` (outline removed, no focus style instead), `no-disabled` (`disabled` used, no style for it) |
| | `transition-all`; `no-reduced-motion` (motion with no `prefers-reduced-motion` rule) |
| | raw values in visible text: `raw-enum` (`IN_PROGRESS`), `raw-datetime` (`2027-03-01T00:00`), `raw-null` (`null`, `undefined`, `NaN`, `[object Object]`), `raw-id` (a UUID) |
| `볼 것` (look) | `raw-word` (a bare status word such as `PAUSED`, or a `snake_case` word), `dot-separator` (facts joined by a middle dot), `emoji`, `title-tooltip` |
| | `accent-fill` (more than 3 accent-filled surfaces in one HTML file), `gradient`, `no-tabular-nums` (a table without `tabular-nums`) |
| | `scatter` (more than 10 spacing values, 7 font sizes, 3 font weights, 4 radii, 3 shadows or 12 hard-coded colors), `margin-over-gap` (more than 6 margins and more margins than gaps) |

- Bring `고칠 것` to 0. If you leave one on purpose, say at handoff which element it is and why.
- Read each `볼 것` and judge; some are right as they are. In a file you just created, fix a `scatter` finding too.
- The accent color is taken from CSS variables whose name holds `accent`, `primary` or `brand`. If an `알림` (notice) line says none was found, pass `--accent`.
- 0 findings still leaves steps 6 and 7: the script does not see content drawn by scripts, real sizes and alignment, or the middle of a transition.

## 6. Check eight things on every screen and state

These survive a clean script run.

1. Accent-filled surfaces (primary button, a switch that is on, a badge background) number three or fewer per screen. When several switches are on or several chips are selected, use the neutral color the product's tokens give to the selected state.
2. Date, time, select and radio controls are not left in the browser's default look (`mm/dd/yyyy`, the default arrow).
3. Touch targets are at least 40px high. Controls on a dense screen follow the height steps in `references/build-rules.md`; measure the area that actually responds.
4. An option that cannot be chosen now (sold out, closed, on loan) is not hidden. It stays visible and unselectable, with its state, a readable reason and when it can be chosen again.
5. Every field that may have no value (assignee, due date, memo) has copy for the empty case.
6. An empty state shows only why it is empty and one next action. A failure state shows only what happened, what the user can do now and one retry button, and it keeps what the user typed.
7. Raw source values (enum, ISO date, id) are turned into words a person reads.
8. After save or submit, a progress indication and the result are visible: success, failure, and the reason when the server refused.

## 7. Operate it

If the screen can be run, do not stop at one screenshot.

- Put in the longest values (a long name, a long title, a long English word, the longest date format) and zero items.
- Shrink to the narrowest width: 360px for mobile, the window's minimum width setting for a desktop app (800px if there is none). Look at the wide side at 1440px.
- Press, wait, and make it fail.
- Finish the primary task without a mouse: Tab, Enter, Space, arrow keys, Esc.
- Show it to a reviewer who sees it for the first time. Give a subagent only the user-and-primary-task sentence from step 1 and one screenshot per state. Do not give the solution, the plan, the code or the conversation: whoever made the screen knows the plan and fills in missing explanations without noticing. Ask four questions:
  1. What is this screen for?
  2. What would you press first to do the primary task?
  3. Where do you get stuck or not understand?
  4. For each tab, button and section name: what do you expect to appear when you press it, and have you seen this word in another app?

  An answer that disagrees with the primary task is a defect to fix. After fixing, use a new reviewer; one who has seen the screen is no longer a first look. Skip this where no reviewer can be started.

Whatever you could not run, operate or show to a reviewer goes into the handoff as not done.

## 8. Hand over as screens

- Compare the problem sentence from step 1 and each requirement in the request with the screen, one by one. If one is missing, go back to the step where it first went wrong.
- Make every section and state visible. Fill what has no data with mock data, and fill lists and carousels to their maximum count.
- Show a change as the changed component cut out, before and after side by side, not as the whole long screen. Per screen, one line `이전 → 이후` (before → after) with only the values that changed. Hand over motion and scrolling as a recording. Say what changed and why in two or three sentences; do not write a document that repeats what the pictures show.
- Attach a checklist table (`대조표`). Pick three to eight items from `references/build-rules.md` and `references/causes.md` that apply to this screen, with columns 「규칙」 (rule), 「지켰는지」 (kept or not) and 「근거」 (evidence). Evidence names the element on the screen and the measured value. For a rule you broke, write why it was deliberate or fix it before handoff.
- When you have a question, show the screen and state it is about first, and ask so that yes or no answers it. Do not ask the user to pick between two options by name; show them side by side. A name calls up a different shape for each person.
- An app screen is done only after it was confirmed on a real device. Without a device, say what was seen on the simulator and what was not seen on a device.

## 9. When someone points at a defect, climb to the cause

Read `references/causes.md`. Write in one sentence the cause that produced the shape that was pointed at, find the other defects the same cause produced, and fix them together. Fixing only the spot that was named gets the next defect of the same cause pointed at.

## When conditions for different device sizes collide

Ask the user which one to keep first. With no answer, keep the narrow-width condition first and say at handoff which order you used.
