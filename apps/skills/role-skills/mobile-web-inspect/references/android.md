# Android device and emulator

Attaches to Chrome tabs and to in-app WebViews that allow inspection. Chrome on Android exposes the Chrome DevTools Protocol (CDP) on a Unix socket inside the device. `adb forward` bridges that socket to a port on this computer, and the official `chrome-devtools` CLI attaches to that port as it would to a local browser. Evaluation, DOM, computed style, accessibility snapshots, clicks, console and network are the CLI's job. This file covers the adb side that the CLI cannot reach, and the pitfalls between the two.

Prerequisites: `adb` and `brew install chrome-devtools-mcp` (it contains the `chrome-devtools` command). A number with a version beside it was observed on that version. Hidden options and error texts can change with the CLI version, so confirm them once on first use.

## Three links

| Link | Made with | Evidence that it works |
|---|---|---|
| adb link (control) | USB cable or wireless | `adb devices -l` shows the device as `device` |
| CDP forward (inspection) | `adb forward tcp:9333 localabstract:chrome_devtools_remote` | `/json/version` returns `Android-Package` |
| Page load | `10.0.2.2` on an emulator, `adb reverse` on a physical device | The page shows in Chrome on the device |

The three fail separately. Inspection can work while the page says `사이트에 연결할 수 없음` (Chrome's "This site can't be reached"). A broken lower layer makes the upper ones look broken as well, so check in this order: adb link, forward, CLI daemon, page.

## 1. Check the device

```bash
adb devices -l
```

- `unauthorized`: the USB debugging prompt is showing on the device. Only the user can tap it, so ask. If they pick `항상 허용` ("Always allow"), it does not come back. Otherwise it returns after the cable is replugged or the device reboots, and sometimes after the screen locks.
- Empty list: first run `adb kill-server && adb start-server && adb devices -l`. This removes every forward and reverse, so set them again afterwards. The adb server is shared by every session on this computer, so the forwards, reverses and wireless connections of other sessions and tools drop too. If `adb forward --list` holds lines you did not set, tell the user before you run it. If the list is still empty, check that USB debugging is on in Developer options, try another cable and port, and for wireless run `adb connect` again. With wireless, the state on the device (pairing, adbd's TCP mode) stays and only the connection on the computer is lost.
- Two or more devices: settle which screen it is (step 1 of `SKILL.md`), then add `-s <serial>` to every command.
- Keep the screen of a physical device on. While it charges: `adb -s <serial> shell svc power stayon true`. Otherwise: `adb -s <serial> shell settings put system screen_off_timeout 1800000`. Both settings stay after the work. Read the original value before changing it (`settings get global stay_on_while_plugged_in`, `settings get system screen_off_timeout`), tell the user you changed it, and restore that value with `settings put` at the end. An emulator usually stays awake already, so leave it alone.

## 2. Set the forward

```bash
adb forward --list                                               # forwards left on every device
adb -s <serial> forward --remove tcp:<port>                      # remove one that you set and no longer use
adb -s <serial> shell 'cat /proc/net/unix | grep -i devtools'    # sockets that can be attached
adb -s <serial> forward tcp:9333 localabstract:chrome_devtools_remote
curl -s http://127.0.0.1:9333/json/version                       # {"Android-Package":"com.android.chrome", …}
```

- Read `--list` before you set a forward. A forward belongs to the adb server: it outlives the command, the agent and the app that set it, and goes away only with `adb kill-server`, unplugging the device or `--remove`. So at the start of a session the list usually holds lines nobody can attribute. A line you did not set may be in use by another session or tool: show it to the user and ask before removing it. A leftover `tcp:9222` hijacks iOS inspection ("Port rules" in `SKILL.md`), so report it even if you do not remove it.
- The socket name says what it is. `@chrome_devtools_remote` is Chrome. `@webview_devtools_remote_<pid>` is an in-app WebView. `@stetho_<package>_devtools_remote` looks alike but is not CDP, and the CLI cannot attach to it even through a forward. No output means nothing exposes a debug socket: Chrome is not running (start it and look again), or the app's build does not allow WebView inspection.
- Use 9333 upward, one port per device (9334 for a second device). Why not 9222: "Port rules" in `SKILL.md`.
- Before setting it, check that `lsof -nP -iTCP:9333 -sTCP:LISTEN` prints nothing. Other debugging tools use this range too. If something holds the port, change your port and leave theirs. Only the numbers in the forward and in `--browserUrl` have to match. The CLI daemon's endpoint is fixed once it starts, so moving later means starting the daemon again.

## 3. Open the dev server on the device

| Target | Address to open |
|---|---|
| Emulator | `10.0.2.2:<port>`. Inside the emulator, `localhost` is the emulator itself |
| Physical device | `localhost:<port>`, after `adb -s <serial> reverse tcp:<port> tcp:<port>` |

- Use `adb reverse` for a physical device. It rides the adb link, so it works over USB or wireless, whatever network the phone is on. Opening by LAN IP fails silently when the phone is on guest Wi-Fi or mobile data, and that failure looks like a problem in the debugging tools. Use the LAN IP only after confirming that the phone is on the same network. If reverse cannot be used, use the address on a VPN that the phone and the computer are both in.
- `adb reverse` survives the app dying. It does not survive `adb kill-server`, a wireless reconnect or replugging the cable. Set it again.
- Before suspecting the device, check that the address opens from the computer. An emulator can check for itself: `adb -s emulator-5554 shell 'curl -s -m 3 -o /dev/null -w "%{http_code}" 10.0.2.2:5174'`.

```bash
adb -s <serial> shell am start -a android.intent.action.VIEW \
  -d "http://localhost:5174/" -n com.android.chrome/com.google.android.apps.chrome.Main
```

## 4. Start the CLI with a session id

```bash
chrome-devtools start --sessionId a0 --browserUrl http://127.0.0.1:9333
chrome-devtools stop --sessionId a0            # at the end
```

- Start with `--sessionId`. The CLI has one daemon per user, and `chrome-devtools start` without it kills the running daemon and takes its place. A daemon attached to desktop Chrome dies the same way.
- `--sessionId` is a hidden option that the help does not show (`hidden: true` in the CLI source). With it the daemon uses a socket of its own (`/tmp/chrome-devtools-mcp-a0-<uid>.sock`), so the Android daemon and the desktop one live side by side.
- The id takes only hex characters and `-` (`/^[a-fA-F0-9-]+$/`). A name such as `android` is rejected with `Invalid sessionId: android`. Use a different id per device (`a0` with 9333, `a1` with 9334).
- Add the same `--sessionId` to every command that follows.

## 5. Pick the page: the tab in front

```bash
chrome-devtools list_pages --sessionId a0      # 1: Example Domain (https://example.com/) [selected]
```

- Every command that works on a page takes a page id, and `select_page` does not set a default for them. Most take it as the first positional argument (`take_snapshot <pageId>`, `click <pageId> <uid>`, `fill <pageId> <uid> <value>`, `navigate_page <pageId> --type url --url <URL>`) and fail with `Not enough non-option arguments` without it. Only `evaluate_script` takes `--pageId <pageId>`, and fails with `specify either a pageId or a serviceWorkerId` without it. A daemon started with `--no-page-id-routing` lets `evaluate_script` alone run without an id; the others still ask for it.
- Work only on the tab that is in front on the device screen. On a tab in the background, `click` answers `Successfully clicked` and focuses nothing: `document.activeElement` stays the same and the viewport does not move. The `visualViewport` numbers are stale there too: the front tab returned `innerHeight` 809 while the background tab returned 837.
- Two signals look like proof of the front tab and are not.

  | Signal | Why it proves nothing |
  |---|---|
  | `document.visibilityState` | Both tabs returned `"visible"` |
  | `[selected]` in `list_pages` | It marks the page the CLI selected, which has nothing to do with the tab on the device screen |

- Confirm the front tab by painting a marker on the page and capturing the device screen. The tab whose marker shows in the capture is the front tab.

```bash
chrome-devtools evaluate_script --sessionId a0 --pageId <pageId> '() => {
  const d = document.createElement("div"); d.className = "__cal";
  Object.assign(d.style, {position:"fixed",inset:"0 0 auto 0",height:"4px",background:"red",zIndex:2147483647});
  document.body.appendChild(d); return "marked";
}'
DID=$(adb -s <serial> shell dumpsys display | sed -n 's/.*displayId 0"\{0,1\},.*uniqueId "local:\([0-9]*\)".*/\1/p' | head -1)
adb -s <serial> exec-out screencap -d "$DID" -p > shot.png
```

- Remove the marker before measuring: `document.querySelectorAll(".__cal").forEach(n => n.remove())`.
- Give `screencap` a `-d` every time. On a device with two or more displays (the emulator's `resizable` profile has two), a capture without `-d` mixes the warning `Multiple displays were found` into stdout: the exit code is 0 and the file written is broken. `-d` does not take the logical number `displayId 0`. It takes SurfaceFlinger's id, which the `sed` above finds. The same lines work on a device with one display. If `$DID` comes out empty, `dumpsys display` has a different line shape on that Android version: find `uniqueId "local:<digits>"` in its output yourself and use those digits.

## 6. Measure

```bash
chrome-devtools evaluate_script --sessionId a0 --pageId <pageId> '() => {
  const el = document.querySelector("<selector>");
  const r = el.getBoundingClientRect(), vv = visualViewport;
  return {
    innerH: innerHeight, vvH: Math.round(vv.height), vvTop: Math.round(vv.offsetTop), scale: vv.scale,
    top: Math.round(r.top), bottom: Math.round(r.bottom), height: Math.round(r.height),
    inlineBottom: el.style.bottom || null, inlineHeight: el.style.height || null,
  };
}'
```

- Measure with `evaluate_script`. It worked five times out of five in testing.
- For keyboard and viewport questions, return `innerHeight`, `visualViewport.height` and `visualViewport.offsetTop` together. When the keyboard comes up, Chrome shrinks the viewport on some devices and pans it on others, and on one device the two can mix from run to run. A number that looks wrong under one behavior is right under the other.
- Raising and dismissing the on-screen keyboard, real touch and device screenshots are in `references/android-input.md`.

## In-app WebView

Only a build in which the app calls `WebView.setWebContentsDebuggingEnabled(true)` (usually a debug build) exposes a `@webview_devtools_remote_<pid>` socket. A release build exposes none and cannot be attached.

```bash
adb -s <serial> shell 'cat /proc/net/unix | grep webview_devtools'
adb -s <serial> forward tcp:9335 localabstract:webview_devtools_remote_<pid>
chrome-devtools start --sessionId a5 --browserUrl http://127.0.0.1:9335
```

- The pid in the socket name changes every time the app process restarts. Do not reuse an old forward; start again from the `grep`.
- One app may expose several WebViews. Read the URLs in `list_pages` to pick one, and if you cannot tell which one the user means, show the list and ask.
- For this path, only the part up to finding the socket and forwarding it was confirmed to match Chrome. It was never run to the end, so confirm each step as you go.

## Wireless

Use it when the cable keeps falling out or the user has to hold the phone. There are two ways, and the choice is whether a cable can be plugged in even once.

If it can, use `adb tcpip`. The port is fixed, and there is no prompt to tap and no code on the device. When Wi-Fi drops, one `adb connect` brings it back.

```bash
adb -s <usb-serial> tcpip 5555
adb -s <usb-serial> shell ip route | awk '/wlan0.*src/ {print $9}'     # the device IP: read it, do not ask
adb connect <device IP>:5555
```

- When adbd restarts (a reboot, or USB debugging or wireless debugging switched off and on), it goes back to USB only. Plug the cable in and run `adb tcpip 5555` again.
- The IP can change on a DHCP renewal. When `adb connect` starts timing out, read it again the same way.
- 5555 stays open on the LAN until adbd restarts. adb's key authentication guards it, so it is not an open shell, but in a cafe or on guest Wi-Fi it is exposed more widely than a pairing port that opens only briefly. Close it with `adb usb` when you are done.
- If `adb tcpip` reports success and `adb connect` is refused, do not dig into it. Go to the pairing code.
- This path is written from adb's documentation and was not tried on a device. The pairing-code path below was.

If no cable can be plugged in, use a pairing code. On Android 11 and later it is the only way that works without USB.

```bash
adb pair <device IP>:<pairing port> <six-digit code>
adb connect <device IP>:<connect port>
```

- The two ports are different numbers. The pairing port and the code are shown in the dialog Developer options → Wireless debugging → Pair device with pairing code (`개발자 옵션 → 무선 디버깅 → 「페어링 코드로 기기 페어링」`), and they live only while that dialog is open. If `adb pair` says it cannot reach the device, the dialog was closed: get a new code.
- The connect port is on the Wireless debugging screen and changes after a reboot or after switching it off and on. `adb mdns services` has returned nothing while mDNS was working, so do not spend time on it; ask the user for the port.
- Pairing outlasts a disconnect. After one, run only `adb connect` again.

Either way the serial becomes `IP:port`. Use the new serial in `-s` and in notes handed to other agents. Forwards and reverses go away with the old serial, so set them again before concluding that inspection or the dev server is broken.

## Do not point a desktop MCP server at the device

If chrome-devtools is also attached as an MCP server, do not change that server's endpoint to the device port and do not add a second entry for the device. An MCP server's arguments are fixed when the session starts, while the forward is made later and the port differs per device. Point the one server at the device and the session loses desktop Chrome. Keep two, and the same tools exist twice with only a prefix apart, and a value measured in desktop headless Chrome gets reported as the Android value without any sign. The numbers alone do not show which side they came from. The CLI picks its endpoint on every call, so it does not have this problem.

## By symptom

| Symptom | Look at |
|---|---|
| The request to `/json/version` is refused | The forward is missing or was removed. It goes away after `adb kill-server`, replugging the cable or a wireless reconnect. Read `adb forward --list` and set it again |
| `curl` works but the CLI cannot attach | Something other than your forward answers on that port. If `lsof -nP -iTCP:9333 -sTCP:LISTEN` shows anything that is not `adb`, move the forward to a free port (9336, say) and start the daemon again on that port |
| Android works, but iOS inspection on the same computer shows Android tabs | A forward sits on 9222. If this session set it, remove it with `adb forward --remove tcp:9222` and set it again on 9333. If it did not, show the line to the user and ask before removing it |
| `Timeout waiting for daemon response` | From `take_screenshot`: do not retry, use `adb exec-out screencap`. From another command: the page is navigating or stopped behind the dev server's error overlay, and the daemon is waiting for it. Retry once and capture the device screen. If the daemon is stuck, `stop` and then `start` |
| The daemon attached to desktop Chrome is gone | `start` was run without `--sessionId` (step 4). Start the desktop one again |
| `click` succeeds and nothing happens | The tab is in the background (step 5). If it is the front tab, something covers the element (`references/android-input.md`) |
| Tapping an input does not raise the on-screen keyboard | On an emulator the on-screen keyboard setting is off. If it is on and the keyboard still stays down, check with `document.activeElement` whether focus really moved (`references/android-input.md`) |
| The `screencap` result does not open as a PNG | `-d` was not given (step 5) |
| A number differs from what the screen shows | The four causes below, most common first |

When a number differs from what the screen shows, check in this order.

1. You measured a tab in the background. Its viewport values are stale.
2. `querySelector` caught an old node left behind by a hot reload. If the value is impossible, do a hard reload and measure again.
3. You measured in the middle of an animation. Chrome pans the visual viewport over about 150 ms and returns absurd values on the way: `innerHeight` 1145 was seen on a viewport 809px high. Measure after it settles. If you need the values on the way, collect several timestamped points, not one.
4. A marker bar that was not removed is still in the DOM.
