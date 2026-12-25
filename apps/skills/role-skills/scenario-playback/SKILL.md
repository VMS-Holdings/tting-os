---
name: scenario-playback
description: Splits a policy or design into scenarios and builds or edits one HTML page where the reader picks a scenario and phone screens, an event timeline and a state table play in time order. Use it for policies, screen flows, failures and edge cases that differ case by case. Not for a working screen or component, a clickable prototype, a single flowchart, or a written policy.
---

# Scenario playback

Build one HTML page from a policy or a design. The reader picks a scenario, and a phone screen, an event timeline and a state table play together in time order. The playback engine and the layout are in the template: you write one JSON data file, and a script checks it and assembles the page.

The page is a mockup that plays a written script. It draws one phone screen at a time and cannot draw a wide desktop screen. What happens on another side (the server, the other party, an operator) is written as timeline channels. When what another person sees on their phone is part of what the reader has to check, the phone shows their screen for the steps where they act, and its `label` says whose screen it is. It is not a working screen or a prototype that reacts to taps.

| File | When to open it |
|---|---|
| `references/data-schema.md` | Before writing or changing data. Keys, screen parts, steps, colors, build messages, page addresses |
| `references/example.json` | When starting a new demo. A subscription-cancellation policy in 5 scenarios |
| `references/full-mode.md` | When the mode is `full`. The screen table to agree on and how to match screens to the real product |
| `scripts/build.py` | Checks the data and puts it into `references/template.html` |

What the template's parts cannot express goes into an `html` part. Edit the template only when the same fragment is needed again and again.

Write the page text and your messages in the language of the request; default to Korean. The template's fixed labels stay Korean.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- `scripts/build.py` and the template are your tools: write the data file and build the page yourself. Where nothing can be run or written, give what can be given without them (the scenario table, the data file as text), say once that the page was not built or checked, and present no page or check result as done. When the user will build it themselves, give the command and say that it needs this skill's script and template.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## 1. Pick the mode

| | `fast` | `full` |
|---|---|---|
| Purpose | Show the flow fast: a draft, something to talk over | Look no different next to the real screens: for review and sharing |
| Screens | Approximated with the default look of the parts | Order, conditions and copy carried over from the implementation or the design mock |
| Screen evidence | Optional. The page itself says the screens are approximations | Every screen carries `source` or `estimated`. The build warns when one has neither |
| Time it takes | Short | Grows with the number of screens |

- Pick by the words of the request. 「빠르게」, 「초안」, 「대충」, 「흐름만」 (quick, draft, rough, just the flow) mean `fast`. 「정확하게」, 「실제랑 똑같이」, 「리뷰」, 「공유용」 (exact, same as the real thing, review, for sharing) mean `full`.
- If the words do not settle it, ask together with the scenario table, and recommend `full` when the page will be shared with another team or reviewed. When you cannot ask, choose on that ground.
- The mode relaxes only how closely screens resemble the product. Flow, API calls, logs and the kind of screen change are facts in both modes: write only what is confirmed. Where nothing is built yet, do not leave out the calls and responses the reader has to follow: write them as examples you set, declared as below.

## 2. Agree on the scenario table

Before writing data, show the scenarios as a table and get it confirmed. Columns: `그룹 · id · 목록에 보일 이름 · 한 줄 결론 · 갈리는 조건` (group, id, name shown in the list, one-line conclusion, the condition that sets it apart). State the mode in the same message, by the page's own name for it and with what it means for the reader: 「빠른 초안(fast): 흐름은 확인한 대로, 화면은 비슷하게만 그려요」 or 「검토용(full): 화면도 실제 제품과 맞춰 봐요」. When you cannot ask back, put the table and the mode in your answer and go on.

The reader of this message will see the page, not the data file. Keep the file's key names and the build checks out of it: 「정해야 할 것」, not `decisions`; 「추정 화면」, not `estimated`. Of the open points, name first the two or three whose answer would add, drop or change the ending of a scenario; the rest can be settled on the finished page.

- Start with the one path that runs to the end unobstructed. Then turn each branch into scenarios: where it stops, and where it goes back to.
- Merge scenarios that reach the same ending by another route. Two one-line conclusions that come out as the same sentence are one scenario.
- What the plan is compared with (a rejected option, a candidate for the next phase) goes into a separate `비교` group, told apart by color.
- Edge cases (invalid input, a feature switched off, an old version) are short: 3 to 4 seconds.
- One demo holds 6 to 15 scenarios. Past 20, split it.
- Groups are named like `끝까지 감` / `멈추거나 돌아감` / `실패` / `비교` (runs to the end / stops or goes back / failure / comparison).
- 「한 줄 결론」 is the scenario's `title`: one sentence of the form 「…하면 …한다」 ("when …, … happens"). 「목록에 보일 이름」 is its `tab`: spelled out, without abbreviations, so that it reads alone. `id` takes letters, digits, `-` and `_`.
- Collect the evidence at this step: the section of the policy document, the code path, the measured number, the decision record.
- Keep two kinds of gap apart. What the policy or design has left undecided is collected for `decisions`: the page lists it at the bottom and can link it to the scenario that shows it. What you set yourself because nothing exists to confirm it against (copy on a screen that is not built, a value the policy does not give) is declared in `assumptions`.

In `full`, the same message carries the screen table: `references/full-mode.md`.

## 3. Write the data

Copy `references/example.json` into the work folder and edit it. The format is `references/data-schema.md`. A scenario reads well at 5 to 12 steps, 5 to 12 timeline lines and 4 to 10 seconds.

**Time**

- The key user action (a tap on a link or button) is t = 0. Context before it gets negative times, and `timeNote` says what t = 0 is.
- Times are example values. Where measured values exist, keep roughly their proportions. A wait of minutes shrinks to a few seconds, and `timeNote` says so.
- A user action gets a `mark`, which stands as a tick on the time bar. Things that happen at the same moment are separate lines at the same t.

**Wording**

- Use one name per channel throughout a demo. Split them like `사용자` (actions), `화면` (visible changes), `서버` (calls and responses), `로그` (records left behind), `알림` (notifications).
- A name not yet agreed on carries 「(가칭)」 ("working name").

**State table and color**

- The state table holds the 5 to 8 variables the reader has to follow: flags, whether a call was made, result values. `key: true` goes on the 1 to 3 of them that split this scenario's flow.
- There are five colors: `ok` green, `warn` yellow, `fail` red, `info` blue, `alt` purple. One color has one meaning. The dot in the scenario list shows the nature of the ending, an axis different from the group, and `legend` gives its meaning: a scenario in group `실패` that retries and gets through takes the color of getting through.
- Red is for failure only. Red used to catch the eye is read as an error. Emphasis is `key`.

**Screens and facts**

- State the kind of screen change (`push`, `pop`, in place) as confirmed. Changes that look the same differ in where Back leads.
- A screen drawn without seeing it is marked `estimated` in `full`; `fast` needs no mark. In neither mode write 「(추정)」 ("estimated") inside the phone screen: it reads as the product's own copy.
- Numbers, code paths and decision states go in only with evidence, attached in `sources`. Code evidence links to an address pinned to a commit.
- No personal names, personal data or tokens.

## 4. Build

```bash
# paths as seen from this skill's folder
python3 scripts/build.py <data.json> --out <page.html>
python3 scripts/build.py <data.json> --check     # check only, writes nothing
```

On any error (`오류`) no file is written. Fix warnings (`경고`) down to 0 too. The messages name the place; `references/data-schema.md` lists the usual causes.

## 5. Check in a browser

The build cannot see content that overflows the phone screen and is cut off. Only the opened page shows it.

- Open the page with `?check` appended. It goes through every step of every scenario and writes what overflows at the very end of the document. Fix until it reads 「문제 0건」 (0 problems).
- `#<scenario id>@<seconds>` opens the page stopped at that moment. For two or three representative scenarios, stop where a dialog, sheet or toast is up and right after a screen change, and look.
- Look once in the light and once in the dark theme (`?theme=dark`), once in a wide and once in a narrow window. From 1100px wide and 600px high the page fits one screen; below that it stacks top to bottom.
- In `full`, also compare with the real screens: `references/full-mode.md`.

With no browser tool but Chrome installed, use the command line. On macOS `chrome` is `/Applications/Google Chrome.app/Contents/MacOS/Google Chrome`.

```bash
chrome --headless --window-size=1280,900 --dump-dom "file://<absolute path of page.html>?check" | sed -n '/id="check"/,$p'
chrome --headless --window-size=1280,900 --screenshot=<shot.png> "file://<absolute path of page.html>?theme=dark#<id>@<seconds>"
```

The check gets a window about 90px lower than requested; the first line of its result gives the real size. Below 500px wide a screenshot only loses its right side, so take the narrow look at 500. A screenshot holds only what the window shows: to include 「정해야 할 것」 and 「화면 근거」 ("screen evidence") at the bottom, ask for a height of about 4,000px.

If the page cannot be opened, say in the handover that the overflow check did not run.

## 6. Hand over

The page loads no outside fonts or scripts, so the one file opens anywhere. On a change request, rebuild to the same file name and the same address: the link readers already hold has to open the new version. Hand over the JSON data file with the page: changes are made there, and the data inside a built page cannot be fed back to the build.
