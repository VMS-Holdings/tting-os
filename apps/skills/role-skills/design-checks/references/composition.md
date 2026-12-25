# Decide layout and components from real content

Read this before drawing a new feature, a UX change, or a visual change whose layout is still open. A small fix does not get this exploration.

If the layout would serve another service after swapping the product name and the accent color, start again from the user's task and the real content. Keep familiar components as they are, and let what is compared, when the decision is made and what happens next decide the placement.

## 1. Decide what the user judges

Fill the right column with real content. 「깔끔한 UI」 ("clean UI"), 「프리미엄」 ("premium") and 「카드형」 ("card style") are not grounds for a decision.

| Decision | Write |
|---|---|
| Seen first | the one real object, value or condition the eye has to reach first |
| Read together | information compared on the same basis or decided in the same context |
| Pressed now | the main action of this state and its result |
| Seen later | information that can wait for an expand, a detail view or the next state |
| Existing standard | the components, variants and tokens to take, and where you confirmed them |

When looking at another product's screen, do not copy the layout whole. Compare the relations between pieces of information, the type hierarchy and how controls are expressed, each on its own. Reading a component's name in a document is not having seen the screen.

## 2. Make two small mockups

With the same content and the same width, make two layouts of the core area that shows first. Each holds the title, real values, the main action and the secondary action. Choose the structures from how the user judges.

| How the user judges | Layouts to try | Default shape to avoid |
|---|---|---|
| Looks at differences between several things and picks one | the same attributes side by side, or a list that shows the differences first | a long description per card, where the same attribute has to be hunted for in each |
| Reads the context and decides one thing | the needed control close to the content it concerns | conversation and controls always split into two side panels |
| Scans things, then checks the detail | keep the list and detail relation; at a narrow width keep the current item | every piece of information on the first screen in identical cards |
| Enters something and checks the result | open inputs one after another, following their order and dependencies | laying out the whole process first as a step indicator and empty panels |

Draw both, compare where the eye lands first, how often the eye travels to compare, where the main action sits and how much information there is. Choose, then widen to the other states. The small mockups may live on a separate review page opened from the finished work.

## 3. Decide values by role

- Decide the alignment axis first. Titles, body, lists and buttons share one left edge. Do not add columns and side panels to fill a large screen.
- Spacing inside a close relation differs from spacing between sections. Do not repeat every area as a box at the same 24px.
- Give one type role each to body text that is read, values that are compared and secondary information. A value's unit and description do not show before the value, and the hierarchy holds with a long title.
- Separate the surfaces: page background, ordinary content, selection, temporary overlay. Do not apply white card, light gray background, border and radius to every area at once. Leave open the areas whose relation is clear without a card or a line.
- Assign color by role: brand, main action, selection, feedback. Keep the colors the product has fixed, and do not pick colors from the impression of the industry alone. Swapping one color for another does not make the design its own.
- When the thing itself is the ground for the judgment, show its real image, screen or attributes. An unverified photo, an abstract SVG or a decorative icon does not stand in for the product's state or performance.

## 4. Finish buttons and inputs first

Build the main, secondary and dangerous actions and the selection elements of the core mockup first. With a design system, tie each role below to its official variant. Even in a standalone HTML file, write one shared implementation and reuse it in every state, including buttons inside a sheet or a message that opens later.

| Role | Visible in the default state | States to check |
|---|---|---|
| Main action | a label that says what runs; a clear surface and contrast | hover, pressed, focus, in progress, disabled |
| Secondary action | lower rank than the main action, still shaped like something pressable | that fading the text did not replace drawing a button |
| Light action, link | a cue in context that it can be pressed; enough area to hit | that it differs from body text. Official ghost and link styles are fine |
| Selection | border, surface and icon consistent before and after selecting | a cue other than color; keyboard; deselecting |
| Dangerous action | a label that makes the target and the result clear | confirm, cancel, running, recovery after failure |
| Input | label, value, a shape that looks editable | focus, error, help text, read-only |

Decorating only the main action and leaving the rest in the browser's default is common. The opposite fails too: a button that is only text, with surface, spacing, alignment and states missing, is not a minimal design.

## 5. Look at what was drawn and fix it

Look at the first screen and at what opens after an action separately. The CSS of the first screen, or a clean script run, says nothing about UI that opens later.

- With the product name covered, the real object and the current task still show. Generic intro copy and unrelated progress status do not take the first screen.
- What is read first leads to what is pressed first. Buttons and sections for things not done now do not compete.
- Text, numbers, images and controls have a hierarchy, not the same box repeated.
- At a narrow width the information to compare and the deciding button stay connected, and a long area before them does not push the current task off the first screen.
- Each border, badge, icon and motion separates some information.
- A recommendation and its real grounds, and proposal, approval and done, are told apart.
- Operating the main action really moves to the next state. No flow is left as an explanatory screen or a decorative button.
- Controls for trying long values, zero items and failure are not mixed in with the tools of the user's main screen.

Do not call a design generic because of one element such as the font, the color or a card. When something is wrong, name the element and the state as the ground.
