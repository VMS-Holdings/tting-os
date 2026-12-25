# From one pointed-out defect to its cause

When a person points at a screen or its wording, climb to the cause that produced that shape, then come back down to the other defects the same cause produces.

## Steps

1. Write down what was said, word for word. Do not paraphrase it.
2. Climb. Write in one sentence what you did not look at, or what you assumed, that produced the shape. A sentence that fits any defect, such as 「사용자를 덜 배려했다」 ("I was not considerate enough of the user"), has to be rewritten. See whether it is one of the causes below. If the complaint is about how you handed over, not about the screen (「화면으로 보여줘」, 「전부 볼 수 있게 해줘」), reread step 8 of `references/build-ui.md`.
3. Come down. Write more than three other defects the same cause would produce. Look in other elements, other states and other screens.
4. Confirm. Find each inferred defect in the real screen or code. Fix those inside the screen that was pointed at together with the original. For those that reach another screen or a shared component, show the list and ask before fixing.

A defect that reading source text can catch is a candidate rule for `scripts/static_check.py`: propose adding it, so the script catches it next time. Change the skill's script only after the user says to.

Fixing defects of the same cause is not the same as adding areas or decoration nobody mentioned. Do the first, not the second.

## Causes

The number in parentheses is the section of `references/build-rules.md` that prevents the cause.

| Cause | What gets pointed at | Also look for |
|---|---|---|
| Undecided values filled with the common shape (1) | browser-default inputs and selects; a cursor that is not a hand; guidance that reads like a welcome greeting; decorative adjectives; motion durations and curves filled in by default because the mockup had none | every value the browser filled (`alert` and `confirm`, `title` tooltips, the default date format, default blue links) and the default scrollbar; a focus ring removed with nothing in its place; press and transition values taken from any service code instead of the design system's tokens |
| Guessing instead of looking (2): neither the mockup received nor the screen made was measured | font sizes and spacing that differ from the mockup; an icon sized to its asset; a gap between an arrow and its box; a background color with no horizontal padding; an icon off the vertical center; an element broken by a line wrap; clipped text; a scroll that moves the whole document | parts of the mockup that were moved and the rest left as old code; motion copied from a reference video by eye; values in the developer tools that differ from the decided ones; overflow when a long name or a long English word comes in; overlap at a narrow width; contrast in dark mode; an image with a squashed ratio; a menu hidden behind another element |
| Only one frame was drawn (3) | an indicator that jerks in and out; a button that vanishes while the cursor moves toward it; a blank page when empty; a spinner that does not say whether input is possible; the next sheet opening while the previous one is still there | double execution on two presses; a button with no progress indication after a press; a scroll position that jumps back to the top when the list refreshes; focus lost on re-render; a screen that does not recover after a failure; a skeleton that draws areas only some people have; a count badge showing 0; a warning banner shown to people with nothing to do |
| Assuming the reader knows what you know (4) | tool names; issues called by number only; pointer words such as `이 문서`; sentences that start with a date and time; process description with no conclusion; a `불가` button that gives no reason | enum values such as `IN_PROGRESS`; ISO times and UTC; an e-mail address shown instead of a name; file paths; raw English error text; `null`, `undefined` and `NaN` printed on screen; a number with nothing to compare it with |
| Not knowing the receiver's present (5) | telling again what is already done or over; sending when there is nothing to tell; a generic suggestion with no fact about the receiver; a question that makes the receiver choose everything with no recommendation | notifications during a meeting or a vacation; a suggestion that overlaps what the user just did themselves; the same notification in several places at once; a badge counting read items as unread |
| Solving by adding (6) | icons and decoration nobody can read; unneeded inputs and buttons; a separate `자세히 보기` button; many first-use questions; separate areas with similar roles | a confirmation dialog on a reversible action; a tooltip and a badge on every element |
| Making each piece separately (7) | the same sentence ending in message after message; one item shown in two areas; a title, description and button that do not match each other; a mockup that differs from the existing design; corners and padding that differ from the box right beside | a different name per screen for the same action; radii, spacing and motion durations that vary; mixed date formats; mixed icon sets; two names for one thing; the old term left elsewhere after a rename; sizes that differ per screen after a shared component was changed |
| Putting the spelling rules above the product's wording (4) | a term unpacked into native words, such as `테이블` turned into `표`; an auxiliary verb spaced apart (`해 보세요`) where the product writes it together; a politeness level the product does not use | corner brackets in copy; numbers spelled out in Hangul; purified words such as `내려받기`; a button label written as a sentence; a period at the end of a label |
