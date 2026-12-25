# iPhone, iPad and iOS simulator

Attaches to Safari tabs and to in-app WKWebViews that allow inspection. `ios_webkit_debug_proxy` (the proxy) exposes WebKit's remote inspector on ports of this computer, and `scripts/ios_eval.mjs` evaluates expressions on such a port. A physical device and a simulator differ only in the command that starts the proxy.

Prerequisites: `brew install ios-webkit-debug-proxy` (it also installs `idevice_id`, which finds USB devices) and Node 22 or later.

Both scripts were tested only against stand-ins that imitate the answers of the proxy, `lsof` and `simctl`. They were not run against a physical device or a simulator. On first use, check that the targets and pages they list match what is really there.

## Two links

| | Physical device | Simulator |
|---|---|---|
| Inspection (proxy to target) | USB cable. Inspection does not travel over Wi-Fi | A Unix socket on this computer, given to the proxy with `-s` |
| Page load (Safari to dev server) | Cannot reach this computer's `localhost` | Shares the computer's network, so `localhost` opens as it is |

A physical device has to be on USB and on the network at the same time. Bind the dev server to a network address and open it by an address the device can resolve. The computer's LAN IP has the fewest unknowns. A host name opens only if the device's DNS answers it, and a name written in the computer's `/etc/hosts` never reaches the phone. Before suspecting the inspection tools, check that the address opens from the computer.

```bash
curl -s -o /dev/null -w "%{http_code}\n" <address the device will open>     # expect 200
```

## 1. Pick the target

```bash
node scripts/ios_targets.mjs
```

It lists every USB device (`기기`) and every booted simulator (`시뮬레이터`), pairs each simulator's socket path (`소켓`) with its name and UDID, and prints the proxy command for each target (`명령`).

| Exit code | Meaning | What to do |
|---|---|---|
| 0 | One target, and it can be attached | Do not ask. Name it and attach with its command |
| 3 | Two or more targets. A simulator shown as `소켓 없음` (no socket) counts | Show the list to the user and ask which one |
| 5 | No target. Or the only target is `소켓 없음`. Or `idevice_id` is missing, so USB devices were not checked and "this is the only one" cannot be said | Prepare as the output says, then run it again |

- A device is missing: it has to be plugged in over USB and unlocked, and the trust prompt on the device accepted. `idevice_id -l` printing its UDID confirms this layer apart from the proxy.
- A simulator is missing or shows `소켓 없음`: it is not booted, or Safari was never opened in it.

### Simulator or physical device

If both can be attached, ask the user which one the page is on. A simulator returns plausible layout numbers even for a problem that occurs only on a physical device, so a wrong pick does not show.

- A simulator is enough for layout and CSS, computed style, DOM state and most JS behavior. The same WebKit runs there.
- A physical device is needed for the real Safari address bar collapsing, `visualViewport` when the on-screen keyboard comes up, the safe-area values of a particular model, touch and gestures, performance numbers, and APIs that use the camera or sensors.

## 2. Prepare the target

The user does these on the device. Ask for all of them at once.

- Turn on Settings → Apps → Safari → Advanced → Web Inspector (Korean UI: 「설정 → 앱 → Safari → 고급 → 웹 인스펙터」). On older versions Safari sits directly under Settings, and the Korean label may read 「웹 속성」. For a simulator, in the Settings app inside it. While it is off, the page list comes back empty. Simulators usually ship with it on.
- Open the tab or webview to inspect.
- Physical device only: also Settings → Display & Brightness → Auto-Lock → Never (`설정 → 디스플레이 및 밝기 → 자동 잠금 → 「안 함」`). iOS cannot be kept awake from the computer, and when the screen locks, the inspection link and the page both stop. If `안 함` is greyed out, Low Power Mode is on and pins Auto-Lock to 30 seconds. Tell the user to set it back when you are done. Simulators do not lock.
- iOS Developer Mode is not needed. It is for native debugging, so do not ask for it.

## 3. Start the proxy and read the ports

Use the command `scripts/ios_targets.mjs` printed. It has two shapes.

```bash
# Physical device: pinned by UDID. Simulators and other phones do not attach
ios_webkit_debug_proxy -c null:9221,<udid>:9222 > iwdp.log 2>&1 &

# Simulator: -s gives the socket. Phones that are plugged in attach as well
ios_webkit_debug_proxy -s unix:<socket> -c null:9221,:9222-9322 > iwdp.log 2>&1 &
```

- `-s` defaults to `localhost:27753`, a port current simulators do not open. Started without `-s`, the proxy does not find the simulator and says nothing about it.
- With `-s`, the simulator takes 9222 and USB devices move to 9223 and up. The same 9222 is a different screen depending on how the proxy was started, and neither side shows an error. The proxy attaches the simulator first when it starts, so starting it again gives the same order. This order is what was observed. When you judge a session you did not start, say which port it makes likely, and let the device list on 9221 settle it before you call a reading the simulator's or the phone's.

  | Started with | 9222 | 9223 |
  |---|---|---|
  | `-c null:9221,:9222-9322` | First device | Next device |
  | `-s unix:<socket> -c null:9221,:9222-9322` | Simulator | First device |

- A simulator cannot be attached alone. The device slot of `-c` takes only a hex UDID, `*` or `null`. The proxy's own name for a simulator, `SIMULATOR`, is read there as a file name and fails with `Unknown file`. So a phone attached next to the simulator is normal: read the device list and use the simulator's port, not the phone's.
- The proxy shows every simulator as name `SIMULATOR`, version `0.0.0`, no UDID. Only the socket given to `-s` decides which simulator it is.
- The OS version in the user agent does not tell targets apart. WebKit froze that number: a physical device on iOS 27.0 and a simulator on iOS 26.1 both reported `OS 18_7`. The app and build marker at the end of the user agent is real.
- One proxy takes one simulator. A second simulator never appears in its list, so start a second proxy on another port range.

  ```bash
  ios_webkit_debug_proxy -s unix:<socket A> -c null:9221,:9222-9322 > iwdp-a.log 2>&1 &
  ios_webkit_debug_proxy -s unix:<socket B> -c null:9231,:9232-9332 > iwdp-b.log 2>&1 &
  ```

After starting, check two things.

```bash
lsof -nP -iTCP:9222 -sTCP:LISTEN      # exactly one line, and it is ios_webki
curl -s http://localhost:9221/json    # the port of each target
# device only       [{"deviceName":"<device name>","deviceOSVersion":"27.0.0","url":"localhost:9222"}]
# started with -s   [{"deviceName":"SIMULATOR","deviceOSVersion":"0.0.0","url":"localhost:9222"}, …]
```

Pass the port you read here as `--port` from now on. Do not assume 9222.

## 4. Pick the page and measure

```bash
node scripts/ios_eval.mjs --port <port> --list
node scripts/ios_eval.mjs --port <port> --page <number, or part of the URL or title> '<JS expression>'
```

- `--list` prints number, app (`appId`), title and URL. One device lists several Safari tabs, background pages of Safari extensions (`safari-web-extension://`) and several webviews of an app together.
- `--page` made of digits only is the number from the list, so `--page 5174` is row 5174, not a port in a URL. Anything else is text contained in the URL or the title. Without `--page`, the script picks a page only when exactly one is left after the extension background pages are set aside.
- Without `--port`, the script reads the device list on 9221 and goes on only when one target is attached and it is on 9222. If it cannot read the device list, it says the target is unconfirmed and goes to 9222.
- Write the expression so that it puts the measured numbers in a plain object and returns `JSON.stringify` of it. The returned string goes to stdout as it is. Target, page and warnings go to stderr.
- Do in-page actions by expression as well: scrolling, clicking, setting a value (`scrollTo`, `click()`, assigning `value`). The tools here cannot send a real touch, so ask the user for the tap that raises the on-screen keyboard.
- A warning (`경고:`) appears when the chosen page's URL is empty, `about:blank` or `data:`. Safari could not reach the dev server and shows an error page, and the value is read from that page. Reopen the page by an address from "Two links", then measure.

| Exit code | Meaning | What to do |
|---|---|---|
| 0 | The value arrived | |
| 2 | Wrong arguments, or Node older than 22 | |
| 3 | Two or more attached targets, or two or more matching pages | Show the list the script printed to the user, ask, then pass `--port` and `--page` |
| 4 | Attached to the wrong thing: the endpoint named itself Chrome, or the debug address points outside this computer | "Something else answers on 9222" below |
| 5 | The proxy, the target or the page could not be reached | "The target left the device list" and "The page list is empty" below |
| 6 | Connected, but no value within 15 seconds | "Evaluation times out" below |
| 7 | The expression threw, or a protocol error came back | Fix the expression |

Use this script and do not compose protocol messages yourself. Current WebKit keeps the page's JS context in a child target, so a bare `Runtime.evaluate` gets `'Runtime' domain was not found`. The script wraps it in `Target.sendMessageToTarget`. A very old WebKit without this structure never sends the `Target.targetCreated` the script waits for; the script ends with exit code 6, and that case is not handled here.

## By symptom 「증상별로 볼 것」

The timeout message of `scripts/ios_eval.mjs` points here by the Korean name.

### Something else answers on 9222

`--list` shows plausible titles and URLs and the WebSocket connects, yet every evaluation times out. Nothing says that you are attached to the wrong thing. When an `adb forward` sits on the same port, what arrives is Android Chrome's tab list ("Port rules" in `SKILL.md`).

```bash
lsof -nP -iTCP:9222 -sTCP:LISTEN
# adb        …  TCP 127.0.0.1:9222 (LISTEN)    adb forward
# ios_webki  …  TCP *:9222 (LISTEN)            the proxy
curl -s http://localhost:9222/json/version
# {"Android-Package":"com.android.chrome","Browser":"Chrome/…", …}   Android Chrome
# <html><title>Error 404 (Not Found)</title> …                       the proxy, which has no such path
```

- Two listening processes mean the ports overlap. The script stops with 4 when the endpoint names itself Chrome on `/json/version`. An endpoint that does not name itself passes that check, so `lsof` is the last evidence.
- A list whose URLs are all `http(s)://` is a clue too. A device that uses Safari extensions usually lists `safari-web-extension://` background pages, and Android Chrome's list has none.
- Find the forward with `adb forward --list`. If this session set it, remove it with `adb forward --remove tcp:9222`. If it did not, another session may be using it for Android inspection: show the line to the user and ask before removing it. Once it is gone, the proxy gets the port at once. If it cannot be removed, or Android inspection is going on as well, move Android to 9333 or start the proxy on another range (`-c null:9321,:9322-9422`).

### Evaluation times out

A connected WebSocket proves nothing. Chrome's debug port accepts the connection too and then never sends WebKit's `Target.targetCreated`. Rule out three causes in this order, and do not take a later one as the cause before the earlier one is cleared. Skipping the order ends in asking the user again and again to unlock a phone that was never reached.

1. Something else answers. This is the section above. One `lsof` settles it.
2. On a physical device, the tab went to the background or the screen locked. WebKit suspends the page and `Target.targetCreated` does not come. Wake the screen, bring that very tab to the front and run again. If the lock stops you twice, do not run again; ask the user to turn Auto-Lock off. A simulator does not have this cause: Safari in the background there still has `visibilityState` `"visible"` and evaluates. Do not ask the user to bring the simulator window forward.
3. The tab was closed or went to another URL after you listed it. Run `--list` again. If it went to an error page (`페이지를 열 수 없음`, Safari's "cannot open the page"), reopen the real URL.

### The target left the device list

`curl -s http://localhost:9221/json` returns `[]`, or the row of the target you were using is gone. The two causes are unrelated, so first settle what was attached. If the proxy was started with `-s`, look at the simulator first.

Simulator. The random part of the socket path `/private/tmp/com.apple.launchd.<random>/com.apple.webinspectord_sim.socket` changes on every boot. When the simulator reboots, a proxy bound to the old path neither exits nor logs anything.

- Only the simulator was attached: the device list becomes `[]`. It looks exactly like a physical device that dropped.
- A phone was attached too: only the `SIMULATOR` row goes away and the phone keeps its shifted port. The device list shows one device on 9223, nothing listens on 9222, and you get `ECONNREFUSED`. It reads like a dead proxy, but the proxy is alive.
- This is the cause when the socket that `node scripts/ios_targets.mjs` shows differs from the socket in `pgrep -fl ios_webkit_debug_proxy`. Stop only the proxy bound to the old socket, by the pid on that line (`kill <pid>`), and start it again with the new socket. Do not use `pkill -f ios_webkit_debug_proxy`: it also stops proxies on other ranges and proxies that other sessions started.
- Leave the proxy running if the phone is working well through it or this session did not start it. Start another one on a different range (`-s unix:<new socket> -c null:9231,:9232-9332`, then `--port 9232`).

Physical device. The screen locked or USB dropped. A running proxy often fails to pick up a dropped device again, so if unlocking and replugging does not help, restart the proxy. Look at `idevice_id -l` before that. If it is empty, the block is at the cable or the trust prompt, and restarting the proxy changes nothing: replug the cable, unlock, and accept the trust prompt if it shows.

### The page list is empty

The target is in the device list, but no page is. Web Inspector is off, or no inspectable page is open. For an in-app webview, check that the build allows inspection. Before any of that, confirm that you are reading the right port: with a simulator attached, 9222 is the simulator and the phone is on 9223.

### Other

- `ECONNREFUSED`: nothing listens on that port. The proxy died, or no target is on that port. Read the device list again first.
- The proxy cannot bind 9222: another debugging tool holds the port. See who with `lsof`, start the proxy on another range (`-c null:9321,:9322-9422`) and pass `--port 9322`. Leave a tool that has the port fixed in a long-running process alone, and move the side that is easy to restart.

## In-app WKWebView

A build in which the app sets `isInspectable = true` on the webview (iOS 16.4 or later, usually a debug build) appears in the page list like a Safari tab, with only `appId` differing. Pick it by URL or title, or confirm it by the app and build marker at the end of `navigator.userAgent`. A simulator behaves the same. A release build has `isInspectable = false` and does not appear in the list.
