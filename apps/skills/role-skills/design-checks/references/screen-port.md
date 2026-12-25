# Checking a ported screen

For screens that ship now (app or web) redrawn as editable layers in a design tool. Someone looking only at that file has to be able to tell what the service looks like today.

## The reference: the screen users get now

- Open the real screen first and capture it from top to bottom. Drawing from code alone gets server-supplied copy, experiment branches and conditionally shown sections wrong.
- Read code at the latest release tag. A working folder stays at the day it branched and can be months old: one port was drawn from a folder more than 2,000 commits behind and held an old screen. Make a read-only copy with `git worktree add --detach <folder> <latest release tag>`.
- For a screen under experiment, draw the side most users see. Look at the targeting condition, not only the split: at 50:50 with a narrow target, most users still see control. An experiment fixed to off in code is the off side whatever the flag says. Put the treatment beside it as a state frame named 「(실험군)」 only when it is needed.
- On the real service, only look. No writing actions: no registering, editing or paying. A chat room can show as read to the other person just by being opened, so do not open it; draw it from code. Replace the account's name, conversations and posts with example values.
- A screen that cannot be opened (a certain state, a permission) is drawn by reading structure and copy from the code as they are. Its verdict is `미대조`, with the tag `코드 기준`.
- One frame holds one whole state. Logged in is the default; logged out gets its own state frame. A frame was once drawn in a mix that was neither.
- Do not reduce a screen with several steps and states to one representative. If you did, tag it `대표 상태만`.
- Copy and numbers are written exactly as the reference screen shows them. Notices and guidance are not shortened or made up.
- An image slot gets the image file the screen's code really uses, not a similar picture or a design-system icon: a line icon was once drawn where the code used a colored image file. An image you could not get, and images the server supplies (banner, thumbnail, chart), stay as a gray slot with a name label and the tag `자리 표시`. Real profile photos of people and documents such as ID cards are not placed.
- For a slot that holds a photo uploaded by a user, pick an example photo that fits the screen's context, and use the same photo for the same item on every screen. No photo showing a watermark, a face, a license plate, an address or a phone number, and no search result of unknown origin.
- Captures are for comparing only. They are not placed in the output as a screen: a screen made of a capture cannot be edited.

## Comparing

1. Capture the drawn frame and place it next to the capture of the reference screen, section by section at the same height.
2. Look at the order of sections and missing sections, copy character by character, spacing and alignment, the shape of icons, the kind of button (color, size), where lines break, the top bar and the bottom buttons.
3. Where they differ, fix only that part and capture once more.
4. After comparing captures, compare structure. Captures alone miss differences in button kind, icon and color token that look alike: a drawing once used a similar-looking token where the code used the palette's blue. From the drawn frame, extract the list of components and icons used and the values not bound to a token, and hold them against the screen's code.
   - Extract a summary first and the full tree only for the part that was flagged (one sheet, one card). A long screen in full is 15,000 to 20,000 tokens; a summary is 100 to 500.
   - Hold against the code: component kind and variant (a button's variant and size), icon names, color and text-style tokens, copy.
   - A value not bound to a token is compared with the code. If the code uses a token and only the drawing has a raw value, bind it to the token. If the code writes the same raw value, leave it: a token would differ from the real screen. Spacing is the exception: when a token with the same value exists, bind to it even if the code wrote a number.
   - A different name is not an error by itself. Compare a component the app wrapped with the design-system component inside it, and the color of a utility class with the token of the same color. If the color really differs, follow the code.
   - A screen whose structure could not be compared gets the tag `미대조(코드)`. Its captures are still compared, and its verdict follows that comparison.
5. Run an audit on each page and see that all of these are 0:
   - empty frames
   - text still holding a component's default copy (「라벨」, 「타이틀」, 「플레이스홀더」 and the like)
   - nodes lying outside the agreed structure
   - frames with no annotation naming the screen's code; the name is the key for finding the code at the next change
   - spacing entered as a number where a token exists

If pages were split among several workers (subagents), run the audit yourself on every page when they finish. A worker's report alone does not make a page done.

If a capture of something drawn in Figma shows blanks, a black background or a clipped list, see `references/figma-pitfalls.md`.

## Syncing again

- Normally the change history sets the scope. Between the release tag last synced and the latest release tag on the day of the request, list the changed files with `git diff --name-only <last tag> <latest tag> -- <screen code path>` and compare again only the screens that use them, including screens that use a child component. Leave out generated files, tests and story files.
- When done, move the base tag up to this tag. Do not move it when only new screens were drawn: existing screens that changed in between are still pending.
- A value that differs per team, such as the base tag, lives on a settings page inside the output file and is read at the start of each run. Kept as one copy in the skill or the repository, it was overwritten by one team after another.
- "No code changed" does not mean the first drawing was right. On one page skipped for having no commits, all 24 screens had differed from the real ones from the start. A full comparison of every screen, whatever the history, is done when the user asks for it.
- When a shell shared by many screens changed, fix the whole file in one pass, not page by page, then check every screen. Fixing in parts leaves some unfixed.
- A screen that no longer ships is moved to an archive area, not deleted.

## A file you take on for the first time

Do not draw everything at once. Get the link to the file to draw in, show the planned page structure as a list and have it confirmed, draw one representative page and finish its comparison, then ask whether to draw the rest. Get an answer at each stage before the next. A value the repository can tell you, such as a code path or the shape of a release tag, is looked up, proposed and confirmed; a value it cannot tell you is asked.

## When it is a mockup of a new feature

A screen that is not in the service yet has no real screen to compare with.

- Do not draw the mockup in the output file that collects the current screens. Four screens were once drawn there because a similar flow existed in the code, and had to be taken back. With no link to the file to draw in, ask for it instead of guessing.
- Copy the current screen the mockup starts from out of the output file. Rebuilding it from code drifts from the output. If it cannot be copied, draw it by the procedure above through to comparison, and write 「원본을 새로 그림」 ("the original was redrawn") in the report. If the output file does not have that screen, do not make one up: say so and ask whether to draw it.
- Compare only the current screen it starts from. Take the values of newly drawn parts by measuring the design system and the code, and write the values you assumed without measuring in the report.
- Show copy that changes as a table before drawing and have it confirmed.
- Do not run the output file's tidy-up script or audit over the whole mockup file: it rearranges other people's areas. Check only the area you drew.

## Added to the report

On top of the common report, write per page 「그린 수 / 전체」 (drawn / total) and 「대조한 수」 (compared). List every place that differs from the real screen with the tags below, and write 「실제 화면과 대조 완료」 ("compared with the real screens") only when there is none.

| Tag | Meaning |
|---|---|
| `코드 기준` | the real screen could not be opened; drawn from code alone |
| `미대조(코드)` | structure was not compared with the code |
| `자리 표시` | an image could not be obtained; left as a gray slot with a name label |
| `대표 상태만` | only one of several states was drawn |
| `예시 값` | names, numbers or photos filled in as examples in place of real values. For a generated photo, say which frame |

The reader may not be a developer. For each changed frame give a link that goes straight to it and one line on what changed, and list separately the screens moved to the archive.
