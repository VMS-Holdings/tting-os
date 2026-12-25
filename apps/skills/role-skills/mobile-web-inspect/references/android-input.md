# Android: clicks, on-screen keyboard, device screenshots, real touch

Use this once you are attached to the front tab, that is, after steps 1 to 5 of `references/android.md`. In the commands, `a0` is the session id chosen there.

There are two ways to give input. Do with the first whatever the first can do, and use the second only where the first does not reach.

| | `chrome-devtools` CLI | `adb shell input` |
|---|---|---|
| Points by | `uid` from the accessibility tree. No coordinate math | Device pixels. Needs calibration |
| Reaches | Inside the page | Everything visible on the screen |
| On-screen keyboard | Raises it (on the front tab) | Raises it |
| Needs the front tab | Yes | Yes, because it really presses the screen |

## Click through the accessibility tree

```bash
chrome-devtools take_snapshot <pageId> --sessionId a0
# uid=3_0 textbox "Name"
# uid=3_1 button "제출"
chrome-devtools click <pageId> 3_0 --sessionId a0
chrome-devtools fill <pageId> 3_0 "hello" --sessionId a0
```

- A `click` on an `<input>` of the front tab takes focus and raises the real on-screen keyboard: `visualViewport.height` went from 809 to 461. So a keyboard problem can be reproduced without coordinates.
- A `uid` is assigned anew by every snapshot. After the screen redraws, take a new snapshot and do not reuse a `uid` from an earlier step.

## On-screen keyboard

An emulator does not show the on-screen keyboard by default. It wires the computer's keyboard in, so focusing an input changes nothing on screen. To look at the keyboard, turn the setting below on first. A physical device does not need it.

```bash
adb -s <serial> shell settings put secure show_ime_with_hard_keyboard 1
adb -s <serial> shell input keyevent 4        # Back. Only while the keyboard is up: it then closes the keyboard alone
adb -s <serial> shell input text "hello"      # types into the focused input
adb -s <serial> shell input keyevent 66       # Enter
```

- `show_ime_with_hard_keyboard` stays on after the work. Tell the user you changed it, and if you mean to restore it, read the original value with `settings get` before changing it.
- Dismiss the keyboard with `keyevent 4` (Back), and only after confirming with the values below that the keyboard is up. Sent while the keyboard is up, it closes the keyboard alone, and the page, the route and any open overlay stay. Sent while the keyboard is down, it is a real Back: the page goes back or the tab closes.
- Do not use `keyevent 111` (ESC). It is delivered into the page and also closes an open dialog or sheet, and the state you were about to measure is gone.
- If the setting is on and the keyboard still does not come up, check with `document.activeElement` whether focus really moved. Tapping an element that wraps the input focuses nothing.

Confirm that the keyboard is up from page values, not from a screenshot. Read them once before raising it and compare with the values after.

```bash
chrome-devtools evaluate_script --sessionId a0 --pageId <pageId> \
  '() => ({innerH: innerHeight, vvH: Math.round(visualViewport.height), vvTop: Math.round(visualViewport.offsetTop)})'
```

The keyboard is up if `vvH` is smaller or `vvTop` is larger than before. Do not decide by `innerH - vvH > 60` alone. On a device where Chrome pans the viewport, the whole difference goes into `vvTop`, and that expression is 0 with the keyboard fully up.

## Device screenshot

```bash
DID=$(adb -s <serial> shell dumpsys display | sed -n 's/.*displayId 0"\{0,1\},.*uniqueId "local:\([0-9]*\)".*/\1/p' | head -1)
adb -s <serial> exec-out screencap -d "$DID" -p > shot.png
```

- It captures the whole screen: the page, the browser's address bar, the on-screen keyboard and the system bars. It is the only way to show a keyboard and viewport problem.
- `chrome-devtools take_screenshot <pageId>` captures the page alone, so the keyboard you want to see is not in the picture. It also timed out four times out of five in one environment, and worked five times out of five on CLI 1.10.1 with Chrome 133 on an emulator.
- `$DID` is the display id that `-d` needs. What happens without `-d`, and what to do when `$DID` comes out empty: `references/android.md`, step 5.

## Real touch

Use it for what the accessibility tree cannot point at: the browser's address bar and tab switcher, keys of the keyboard, system permission dialogs, gestures.

`adb shell input tap` takes device pixels, and what you measure in the page is CSS pixels.

```
deviceX = cssX * dpr
deviceY = topOffset + (cssY - visualViewport.offsetTop) * dpr
```

`dpr` is `devicePixelRatio` as it is. `topOffset` is the screenshot row on which the page's `y=0` lands, and it cannot be computed: it depends on the height of the status bar and on whether Chrome's address bar is at the top or at the bottom. Measured values ran from 63 (emulator, address bar at the bottom) to about 98 to 101 (a mid-range physical device). A tap at a guessed value lands on empty space.

### Calibrate

Paint three bars at known CSS positions, then capture the screen with the two lines under "Device screenshot" above, and read the rows the bars are on.

```bash
chrome-devtools evaluate_script --sessionId a0 --pageId <pageId> '() => {
  document.querySelectorAll(".__cal").forEach(n => n.remove());
  const mk = (top, color) => { const d = document.createElement("div"); d.className = "__cal";
    Object.assign(d.style, {position:"fixed",left:"0",top:top+"px",width:"100%",height:"4px",
      background:color,zIndex:2147483647}); document.body.appendChild(d); };
  mk(0,"red"); mk(200,"lime"); mk(400,"blue");
  return {dpr: devicePixelRatio};
}'
```

- `dpr = (lime row - red row) / 200`. It has to equal `devicePixelRatio`.
- `topOffset = red row`.
- Check that `red row + 400 * dpr` equals the blue row. This check is why there are three bars: the third one catches a misread value.

On an Android 16 emulator the rows were red 63, lime 588, blue 1113. `dpr = (588 - 63) / 200 = 2.625`, equal to `devicePixelRatio`; `topOffset = 63`; and blue fits, `63 + 400 × 2.625 = 1113`. An element at `cssY` 288 is then tapped at `63 + 288 × 2.625 = 819`.

Remove the bars before measuring. They are `position: fixed` with the highest `z-index`, so they spoil hit testing and layout reads.

```bash
chrome-devtools evaluate_script --sessionId a0 --pageId <pageId> \
  '() => { document.querySelectorAll(".__cal").forEach(n => n.remove()); return "cleaned"; }'
```

Calibrate again whenever the height of the part the browser occupies, such as the address bar and the toolbar, changes. When the keyboard comes up, Chrome collapses the toolbar and `topOffset` moves.

### Tap and drag

```bash
adb -s <serial> shell input tap <deviceX> <deviceY>
adb -s <serial> shell input swipe <x1> <y1> <x2> <y2> <durationMs>   # at 300 ms it is read as a real drag
```

Before tapping, check that the target is on top. An error overlay or the backdrop of a modal takes the touch and shows nothing.

```bash
chrome-devtools evaluate_script --sessionId a0 --pageId <pageId> '() => {
  const el = document.querySelector("<selector>"), r = el.getBoundingClientRect();
  const hit = document.elementFromPoint(r.left + r.width/2, r.top + r.height/2);
  return {onTop: hit === el, hit: hit?.tagName + (hit?.id ? "#" + hit.id : "")};
}'
```

- Confirm that the touch arrived by reading `document.activeElement`.
- On an emulator, `input keyevent` and `input tap` have taken several seconds to reach the page. Wait generously before measuring, and do not read one erratic result as a bug.
