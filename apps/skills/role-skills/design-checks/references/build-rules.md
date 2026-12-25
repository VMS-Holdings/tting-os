# Values and rules while building

Each section closes one gap an agent tends to leave. Where the product's design system fixes a value or an official variant, that wins over anything here.

## 1. Leave no value undecided

A value you do not set is set by the browser and by the average of everything the model has seen. Use the steps below only when the mockup, the design system and the neighbouring screens all lack the value. Pick per role and declare the picks as CSS variables. The table is not a mold for giving every screen the same look. For the values and states a screen shows, check which fields the source data really provides, and do not invent the ones it lacks.

| What | Steps | Use |
|---|---|---|
| Spacing | 2, 4, 6, 8, 12, 16, 20, 24, 32, 40px | icon to text 4 to 6; inside a group 8 to 12; between groups 16; between sections 24; top of the page 40 |
| Font size | 12, 13, 14, 16, 18, 20, 26px | long body text and the main text on mobile start at 16; dense short items start at 14. Size a title by its real length and rank; do not repeat the same large title on every panel |
| Font weight | 400, 500, 700 | body 400; labels and controls 500; important titles and values from 700. Do not give every title and button the same weight |
| Text color | three grays: body, secondary, faint secondary | color only where it means error, notice or success |
| Radius | 4, 8, 12, 16px, pill | by role: small control, standalone container, overlay. An ordinary area needs no rounded box around it |
| Height | 32, 36, 40, 52px | button inside a table 32; toolbar button and filter 36; form input and default button 40; 52 only for the primary button at the bottom of a mobile screen. Checkbox and radio 20; switch 24 high |
| Line | 1px, one light gray | one line below instead of a box around |
| Background | the base and one secondary a step darker | hover is one step darker. Where selection and hover overlap, as on a row, mix in a tint with `color-mix` |

- Space elements with the parent's `gap`, and keep one gap in one place. Splitting it between two neighbours, or giving the first list item an exception margin, makes the value in the developer tools differ from the value decided.
- Contrast between text and background is at least 4.5:1 for body text and 3:1 for large text. The edge that shows where an input is and the part of a control that shows its state, such as a switch's track when off, keep at least 3:1 against what is next to them. Decide the text color on a filled surface by checking it against that surface.
- Build hierarchy from position, size, weight and spacing first. Once the order reads in grayscale, assign colors by role: brand, action, selection, state. Do not freeze the grayscale draft as the final look.
- The main action of the current decision is the most visible thing. The brand color is not always the answer for the primary button: choose among the product's official variants (filled neutral, soft neutral, outline, ghost) by role. A secondary action still looks pressable and keeps its touch target.
- Use a shadow only on what floats above other content (panel, menu, dialog), and one shadow level for everything floating on a screen. No gradient on a flat work screen. UI laid over a photo or illustration may use the translucent background or gradient it needs to stay legible. No emoji.
- Positions and sizes are whole pixels. Fractions are for line thickness only.
- Give pills and badges their volume with padding matched to the font size, not with a fixed height or a thick border.
- For inputs, selects, checkboxes, radios and buttons, remove `appearance` and set height, border and focus indication. Keep a select's arrow more than 12px from the right edge. Solve dates with period presets first; when one date has to be picked, use the product's date picker component.
- Everything pressable has `cursor: pointer`; when it cannot be pressed, `not-allowed`.
- `alert` and `confirm`, `title` tooltips, the default date format of `toLocaleString` and default blue links are also values the browser filled in. Replace them with the components and the date format of the neighbouring screens.
- A value that exists nowhere, such as the distance and curve of an entrance motion, is not closed with a common value. Use the durations in section 3 and hand over the rest as a prototype whose values can be changed, to decide together. Remove the controls once the values are decided.
- Choose a font for the product's language and the amount of reading, and check Hangul support, digits that have to be compared, long sentences and the weights that really exist. Do not bring in a new font to avoid a common one.
- Friendly does not mean a warm-colored background. On a neutral background it shows in tone of voice, spacing and how controls respond. Use the product's color sparingly, to separate the main action, selection and state, without removing color so far that hierarchy and character go too.
- Remove intro copy and decoration that would still fit if another product's name were swapped in. Do not change familiar navigation or controls to look distinctive.

## 2. Measure

Neither the mockup nor the rendered screen is guessed from code or by eye.

What you received:

- Use the text styles of the product's design system. Check the mockup tool's preview font and the font the real platform is set to separately.
- Size icons and images to the frame in the mockup. The padding inside the frame is the designer's optical correction, and sizing to the asset loses it. Check whether the asset moves or is a still image.
- Do not move part of a mockup into code and leave the rest as the old code. Point at typos in the mockup, differences between frames and places that differ from the product's existing wording, and ask before fixing them.
- For a reference video or screen, measure time, distance and curve frame by frame, turn them into numbers and show the measurements.

What you made:

- Read the computed value of the rendered element, not the value written in the code. What a person sees in the developer tools has to equal the value decided.
- Asked to fix a spacing, measure and show the current value first. If the number the person said equals the current value, ask whether they mean it should look further apart.
- Text in a horizontal layout gets `min-width: 0` together with a line limit, so a long value neither overflows nor pushes its neighbour.
- A name inside a card is cut to one line, and the badge and meta next to it are fixed so they do not shrink. Titles and notification sentences are not cut to one line: show up to two or three. An amount or a button label does not wrap with one or two characters on the next line.
- Elements that belong to each other (a bubble and the options in it, a message and its button, an item and its sub-items) share one frame or are tied by indent and a line, so it is visible what belongs to what.
- For anything whose position depends on alignment (dialog, sheet, menu, toast, a centered empty state, an icon and text on one line), measure the position on the rendered screen. Open what is closed and measure after the motion ends. A global reset (`* { margin: 0 }`) or the parent's alignment often wipes out the browser's default alignment.
- Show the 360px, 768px and 1440px screens together on one sheet.
- Decide a responsive layout by the current window width, not by device name or orientation. Use several columns when each column can be read and operated within the content width left after navigation and system areas. Check while the width changes too: rotation, folding and unfolding, split screen.
- Content and controls stay clear of the camera and system navigation areas; a background may run to the edge. Add the current system inset per side to the existing padding or to the position of floating elements, but not twice when a parent or component already did. Keep the base spacing when the inset is 0.
- Switch the system font size between default and large and see that titles, body text and buttons are not clipped and do not cover each other. The task can still be finished when lines and heights grow.
- An element that gets a background color, hover included, has at least 4px of horizontal padding. An icon does not touch text or the edge of its box.
- Only the area whose content overflows scrolls; the whole document does not move with it. After sending a message, or entering through a notification, the view is already scrolled to where the target is visible.

## 3. Draw time, not one frame

One frozen screen is part of a screen. Write down the states below and decide what moves between one state and the next.

| What | States to write down |
|---|---|
| Element | default, hover, the moment of pressing, keyboard focus, selected, disabled, in progress |
| Screen | first, waiting, has content, empty, failure, overflow |
| Data at its ends | first use and after many uses; a number at its most digits; text at its longest. Try them in every screen state |

- For an element that shows by condition, write the cases as a table and decide show or hide for each. A count badge is hidden at 0. States of one screen keep the same title and structure and change only what differs.
- Pressing darkens the background beyond hover and shrinks the element by about 2px. Keyboard focus is a ring: a 2px line at a 2px offset. If the design system has tokens for pressing and transitions, use them. Disabled fades the color and switches off the press response.
- Hover or press never makes the element disappear, wrap to another line or push its neighbour. A button that appears only on hover has its place reserved from the start.
- Closing a dialog returns focus to the button that opened it.
- Something changes within 0.1s of a press. An action that may take longer than 0.3s shows progress inside the button, and two presses run it once.
- Before adding motion, ask whether anything has to move. Move only when the user has to notice what changed or follow where something went.
- Put motion on the one property that changes; no `transition: all`. If the product has a motion standard (duration tokens, spring values), use that one standard for every transition. Otherwise color 150ms, appearing 200ms, disappearing shorter than appearing at 100ms. Switch motion off under `prefers-reduced-motion`.
- Motion seen many times a day (expanding a list, switching tabs) takes 100ms or less, or is removed.
- When a screen or sheet changes, order the leaving and the entering so there is neither an empty moment nor an overlap. From sheet to sheet, open the new one after the old one has fully closed.
- What is one unit of meaning, such as a card or a row, moves together and is not split. Where an automatic scroll arrives, leave 16px above instead of sitting flush with the edge.
- Delay a waiting indicator by about 300ms so that a short wait shows nothing, and draw it as a skeleton shaped like the content. The skeleton holds only areas everyone always has, at the lengths of the real screen.
- A wait of more than a few seconds says in human words what is being done now, not a fixed phrase.
- A screen you enter to look at something (sheet, modal, detail) always has a way out: close or back.
- What changes without user input (sorting, counts, auto refresh) has a decided when and how.
- Draw a pressed action as a flow through success, failure and empty.
- A reversible action gets undo instead of a confirmation. A confirmation dialog is for irreversible actions only.
- What an agent prepared and what is actually settled are different states. Proposal, the user's approval, the other party's reply, running and done do not share one look and one wording. When an important condition changes, such as the amount or the target, the earlier approval is not reused: the changed condition is confirmed again.

## 4. Write in the reader's words

Someone who saw neither the conversation nor the code has to understand from the screen's wording alone.

- Keep tool names, function names, enum values, error codes and file paths out of the wording. Refer to an issue or a PR by what it is about, not by its number.
- Use the name of the thing instead of a pointer word such as `이 문서` or `해당 건`. Do not start a sentence with a date, a time or a prefix such as `누구의 답글:`.
- A button names the result you get after pressing it, as a short noun phrase: `알림 끄기`, not `설정`. It is not a sentence and has no period. Section names, date separators and author marks are also short, like one name.
- Do not line up several facts on one line with middle dots or bullet glyphs (`3분 전 · 작성자 · 공개`), whether typed in the copy, added through CSS `content` or produced by `join` in code. Write a sentence, or place each fact separately and tell them apart by spacing, size and color.
- Show a link to a document or page as a preview with icon, title and one line of description, not as the raw address.
- A button that cannot be pressed says the state the user is in, not `불가`. Words in a list share one part of speech (`대기, 진행, 완료`).
- One sentence holds one thing. Leave out the process; keep the result and what to do next.
- Write numbers as digits with a unit (`3개`) and give the comparison that makes them judgeable: last week, the target.
- Follow the tone and level of politeness the product already uses. Do not repeat the same sentence ending or the same opening word in a row.
- Prefer the name the field already uses to a name coined by translating an English concept.
- The product's and the colleagues' spelling wins over the spelling rules. Technical terms stay as people use them (`테이블`, `버전`). When unsure, count both spellings on existing screens; on a tie, or with no existing screen, keep the spelling of the file you are editing. No purified words, no terms unpacked into native words, no corner brackets, no decorative adjectives, no welcome greeting.
- Do not word a message as pointing out what the user failed to do. Say what happened and what you suggest.
- Match the tone to the moment. At an uncomfortable moment (error, rejection, leaving) give the cause and the next step politely; at a finished moment say what got done. An action for leaving, such as delete or turn off, gets no inducing words like `모두` or `한 번에`.
- Do not manufacture trust with unverified performance numbers, reviews, reasons for a recommendation, or the other party's consent or completion. At handoff, separate example data used in a mockup from facts you verified. Where the source or the uncertainty changes the user's judgment, make it checkable close to the content it concerns.

## 5. Check that now is a time to speak

Only for screens that speak first: notifications, suggestions, briefings.

- With nothing to tell, send nothing.
- Before sending, write down how you know whether the receiver already did it or it is over, and what they are doing now. If there is no way to know, do not send, or ask.
- A suggestion holds one fact taken from the receiver's schedule, conversations or goals, and a concrete action already prepared.
- When offering a choice, decide the recommendation first and present it. Ask for confirmation only when the receiver's schedule, conversations and goals gave no basis for one.
- What runs the moment it is pressed shows its result before the press.
- A wrong guess withdraws quietly. A suggestion that was ignored is not shown again, and the same item is not shown in two places at once.

## 6. Seven questions for removing

Ask them of each element once before drawing and once after. If any answer points to removal, remove, merge or demote.

1. If this is removed, who can no longer do what? No answer: remove. A decorative icon, or a section title or divider with no content, has no answer. A picture that lets the thing be recognized faster than text, or that separates items, has one.
2. Is this what the user came to this screen for? If not, demote it or move it to another screen.
3. Does it have to be known now? If later will do, fold it or show it at the moment it is needed.
4. Can a default replace it? If most people choose the same value, do not ask: set the default and leave it changeable.
5. Can it merge with the step before or after? A step that only confirms, or picks the same thing again, merges.
6. Is the same thing said twice? When title and body, or button and help text, say the same, keep one. A summary that shows the same information again goes too.
7. Is exactly one thing prominent? When more than two strong colors, large texts or badges compete, keep the one for the primary task.

- An element that competes with the primary task is demoted or removed. A button with no meaning in the current state is removed, not kept with shorter text.
- Asked to add something, look for what to remove first. If the new element takes over the job of an existing one, replace it; if removing an existing element frees room and attention, add after that.
- Do not add text that explains the screen. A line under the title, a sentence introducing the feature, a summary on each card, a caption saying where the content came from (`출처: 메일`, `최근 대화를 바탕으로 정리했어요`): the user's task is the same without them, so they go. Link the source on the name of the original only when the user has to open the original to verify.
- When opening is the only action, there is no separate `자세히 보기` button: the card itself opens. With two or more actions, use buttons.
- Add a discovery device (first-visit hint, conditional badge) only when the screen gives the user no other way to learn that a new feature exists, and say in one line at handoff why you added or removed one.
- Fold optional inputs and rarely used functions. A value people change often is not put inside a menu: it is out where it can be changed directly. Ask a first-time user around 2 questions.
- Merge areas with similar roles.
- A card separates independent objects or units of operation. If the relation still holds without border, background and shadow, group with alignment and spacing. Do not repeat same-sized cards for information with different roles, and do not nest a card in a card to stand in for hierarchy.
- When every section repeats the same badge, icon, three-column layout, big number or entrance effect, check again that each one separates real information or a real action.

## 7. Put it next to the neighbouring screens

- The same action and the same object keep the same name. Removing something is not `삭제` on one screen, `지우기` on another and `빼기` on a third.
- What behaves differently looks different, and what behaves the same looks the same. Buttons with one role use one variant. Primary, secondary and dangerous actions differ by background, border, text and position; hierarchy is not left to color alone. A state indicator looks different from a control, and elements side by side in a row have the same height.
- When the design system has a component for the role, use its official options instead of drawing your own or wrapping one to imitate it.
- When fixing one spot, compare corners, padding and text with the neighbouring elements of the same role in the same pass.
- After changing a shared component, look at every screen that uses it. If several screens change together, or a screen whose use is unclear would have to be deleted, show the list of affected screens first and ask.
- When a term changes, collect every place it appears (badge, title, chip, help sentence, button) and change them in one go.
- When writing a message, compare it with the last five messages sent and look for a repeated sentence ending or structure.
- When the neighbouring screens have no fitting pattern, compose one only from their tokens and components, and say at handoff that it is a new pattern.
- A mockup may be one example of a pattern. Find the other screens that use the pattern, show the candidates as a table grouped by kind, implement the group that is chosen first and have it confirmed on screen.
- Changing the condition under which an element shows is handled apart from how the screen looks. Show the table of cases and change it after it is confirmed.
