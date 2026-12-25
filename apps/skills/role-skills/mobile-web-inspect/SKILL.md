---
name: mobile-web-inspect
description: Attaches from the computer to a web page or in-app web view on an iPhone (simulator included) or Android device, reads styles, box sizes and the viewport with the keyboard open as numbers, tries a fix on that page, and finds out why values look wrong or evaluation hangs. Use it for layout or keyboard problems that appear only on a phone. Not for desktop browser debugging, native screens, or pixel comparison of screenshots.
---

# Inspect a web page on a phone

Attach from this computer to the page showing on an iPhone, an iOS simulator or an Android device, read `getComputedStyle` and `getBoundingClientRect` as numbers, and try a fix on that page before editing code. Use it for layout and on-screen keyboard problems that show only on the phone, and when an attachment returns odd values or times out. It does not drive native screens, launch apps or compare pixels.

At every step, get evidence of where you are attached. Most failures here raise no error: attached to another device, another tab or another browser, you still get plausible numbers.

Write the output in the language of the request, Korean by default.

## Answer the request first

The rules below are what is easy to miss in this kind of work. They do not replace reading the request.

- Give the user what they asked for, in a form they can use as it is, before anything else. A step, section or table from this skill that they did not ask for goes in only when leaving it out would mislead them. A slot of a report with nothing to say for this request is dropped, not filled with 「없음」, unless its file says the slot stays.
- The scripts of this skill are your tools: run them yourself when a device or simulator can be reached from here. Where nothing can be attached or run, give what can be given without measuring, say once that nothing was measured, and present no value as if it were read from the device. When the user will run things themselves, start from the tool they are already attached with: give the port to use and the expression to evaluate there. A `scripts/…` command is added only as an option, with a note that it comes with this skill.
- A threshold or rule from this skill is a default from past practice. When one decides something in the answer, give the reason in the user's terms instead of citing the rule, and use the user's own figure when their situation gives one.
- The rules cover the common misses. Look also for what this request alone needs.

## What to read

| Target | Read | Tools |
|---|---|---|
| Safari tabs and in-app WKWebViews on an iPhone, iPad or iOS simulator | `references/ios.md` | `ios_webkit_debug_proxy`, `scripts/ios_targets.mjs`, `scripts/ios_eval.mjs` |
| Chrome tabs and in-app WebViews on an Android device or emulator | `references/android.md` | `adb`, `chrome-devtools` CLI |
| On Android: raising and dismissing the on-screen keyboard, real touch, device screenshots | `references/android.md` to attach, then `references/android-input.md` | `adb shell input`, `adb exec-out screencap` |

The scripts use only Node 22+ built-ins and connect only to ports on this computer (localhost). Arguments and exit codes are in `references/ios.md`.

- `scripts/ios_targets.mjs` lists the iOS targets that can be attached and prints the proxy command for each. Read-only.
- `scripts/ios_eval.mjs` evaluates one JS expression on the chosen page and prints the value. It stops without a value when no port was given and two or more targets are attached, when two or more pages match, or when the endpoint says it is Chrome.

## Scope

- In: what is inside the page. Layout and CSS, computed style, box sizes, DOM state, JS behavior.
- On Android also the on-screen keyboard and `visualViewport`. When the keyboard comes up, Chrome on Android sometimes shrinks the visual viewport and sometimes pans it, and its address bar may sit at the bottom. Desktop device emulation reproduces none of this. On iOS the same needs a physical device, and the user does the tap that raises the keyboard.
- Out: native screens on the way to the webview, launching apps, system permission dialogs, app switching, and how the screen looks in pixels. Use the automation tool for the simulator or device, and its screenshots. This skill yields layout numbers. One exception: on Android, a permission dialog that appears while you are on the page can be tapped with a real touch through `adb` (`references/android-input.md`).
- Desktop browsers: use the devtools already in use.

## Procedure

You need the URL of the page, the element to measure and the target the page is on. For whatever is unknown, show the list from the step below and ask.

When the user has already measured and asks whether the conclusion holds, answer that, say what was not confirmed, and list the checks only up to the one that settles it. Steps 6 and 7 are for work you carry out yourself.

### 1. Pick the target

List what can be attached now: `node scripts/ios_targets.mjs` for iOS, `adb devices -l` for Android.

- Two or more targets: stop, show the list to the user and ask which one shows (or will show) the page. Do not infer it from the wording of the task ("a mobile Safari problem, so the phone") and do not take the first row. A phone plugged in for other work is on that list too, and a wrong pick still returns plausible numbers.
- One target: do not ask. Name it and go on.
- iOS with both a simulator and a physical device available: also settle here which of the two to use ("Simulator or physical device" in `references/ios.md`).

### 2. Make the inspection link and confirm who answers

Attach in the order the reference gives. Then record the evidence of who is answering.

| | Evidence |
|---|---|
| iOS | The port of each target, from `curl -s http://localhost:9221/json`. Port 9222 is not always the target you meant |
| Android | `Android-Package` in the answer of `curl -s http://127.0.0.1:<port>/json/version` |

### 3. Check that the page opened on the device

Inspection and page load travel different paths. Inspection can work while the device's browser cannot reach the dev server and shows an error page; the values you read are then the error page's. The address a device uses for a dev server on this computer differs per target and is in the reference.

### 4. Pick the page

One target lists several inspectable pages: several tabs, extension background pages, several webviews of one app. If you cannot tell which one the user means, show the list and ask. An expression run in the wrong webview, a style-changing trial above all, touches a screen nobody is looking at.

On Android only the tab in front answers correctly (`references/android.md`, step 5).

### 5. Measure

- `getComputedStyle` and `getBoundingClientRect` are accurate for an element that is off screen. You do not need to scroll to measure.
- Read several values in one expression and return them as JSON. It saves round trips.

```bash
node scripts/ios_eval.mjs --port <port> --page <part of the URL> '(() => {
  const el = document.querySelector("<selector>");
  const r = el.getBoundingClientRect(), cs = getComputedStyle(el);
  return JSON.stringify({ w: Math.round(r.width), h: Math.round(r.height), height: cs.height, position: cs.position });
})()'
```

iOS takes one expression and returns a string. On Android, `chrome-devtools evaluate_script` takes a function (`() => { … }`) and returns an object; the example is in `references/android.md`, step 6.

### 6. Try the fix on the page first

This confirms the cause and validates the fix before any code changes. Set `el.style`, then read `getBoundingClientRect()` again: the read recomputes layout, so the number reflects the change. Apply several candidates one after another in one expression and revert each.

```bash
node scripts/ios_eval.mjs --port <port> --page <part of the URL> '(() => {
  const el = document.querySelector("<selector>");
  const m = () => Math.round(el.getBoundingClientRect().height);
  const out = { before: m() };
  el.style.padding = "0"; out.padding0 = m(); el.style.padding = "";
  el.style.height = "100%"; out.height100 = m(); el.style.height = "";
  out.after = m();
  return JSON.stringify(out);
})()'
```

The candidate that makes the number right is what to change in the source. If `after` differs from `before`, something was not reverted.

### 7. Clean up and report

- Android: remove the markers and bars you painted on the page to confirm the front tab or to calibrate touch coordinates. Left in place, they spoil the next measurement.
- Android: remove the forward you set (`adb -s <serial> forward --remove tcp:<port>`) and stop the CLI daemon (`chrome-devtools stop --sessionId <id>`). A forward outlives the session, and the next person inherits a port nobody can explain.
- Tell the user which device settings you changed. The Android emulator's on-screen keyboard setting stays on. iOS Auto-Lock has to be set back by the user. Restore an Android device's screen-off setting to the value you read before changing it.
- Report each value with the target and the page it was read from and the evidence that confirmed them. If you measured on a simulator something that only a physical device can settle, say so.

## Port rules

| Used for | Port |
|---|---|
| iOS proxy, device list | 9221 |
| iOS proxy, targets | 9222 upward, one per target |
| Android `adb forward` | 9333 upward, one per device |

Do not put an Android forward on 9222. It is the port people usually give `adb forward` and also the iOS proxy's default. When both are up, the proxy binds every address (`*:9222`) and `adb forward` binds `127.0.0.1:9222`, and macOS (BSD sockets) hands a request to the more specific binding. Every request to `localhost:9222` then goes to Android Chrome. Both processes start without error and both serve JSON of the same shape, so the iOS side receives a healthy-looking list of Android tabs, the Android side shows no symptom, and a diagnosis that starts from the wrong list stays consistent to the end.

- Use 9333 on days without iOS work too. A forward stays after the session that set it, and a `tcp:9222` from days ago intercepts today's iOS inspection.
- Before using a port, look at who listens: `lsof -nP -iTCP:<port> -sTCP:LISTEN`. A proxy port has to show exactly one line, `ios_webki`. A port you are about to forward has to show nothing.
- To tell who answers, run `curl -s http://localhost:<port>/json/version`. Chrome names itself with `Android-Package` or `Browser`. The proxy has no such path and returns 404.
