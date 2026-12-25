#!/usr/bin/env node
// iOS Safari 탭이나 앱 안 WKWebView 에서 JS 식 하나를 평가해 값을 낸다.
// ios_webkit_debug_proxy 가 이 컴퓨터(localhost)에 열어 둔 포트에만 붙는다.
//
//   node ios_eval.mjs [--port <포트>] --list
//   node ios_eval.mjs [--port <포트>] [--page <번호|주소나 제목의 일부>] '<JS 식>'
//
// --port 를 주지 않으면 기기 목록(9221)을 읽어, 붙은 대상이 하나이고 9222 에 있을 때만 나아간다.
// 값은 표준 출력으로, 알림은 표준 오류로 낸다.
//
// 종료 코드
//   0  값을 받았다 (--list 는 목록을 냈다)
//   2  인자가 틀렸거나 Node 가 22 보다 낮다
//   3  고를 수 없다: 붙은 대상이나 맞는 페이지가 둘 이상이다
//   4  붙은 곳이 다르다: Chrome 이라고 밝힌 끝점이거나 디버그 주소가 이 컴퓨터 밖이다
//   5  없다: 프록시, 대상, 페이지 가운데 하나에 닿지 못했다
//   6  답이 없다: 연결은 됐는데 15초 안에 값이 오지 않았다
//   7  식이 예외를 던졌거나 프로토콜 오류가 났다

const DEVICES_PORT = 9221;
const DEFAULT_PORT = 9222;
const WAIT_MS = 15000;
const USAGE = [
  "쓰는 법",
  "  node ios_eval.mjs [--port <포트>] --list",
  "  node ios_eval.mjs [--port <포트>] [--page <번호|주소나 제목의 일부>] '<JS 식>'",
  "--page 에 숫자만 쓰면 --list 가 보여 준 번호이고, 아니면 주소나 제목에 든 글자다.",
].join("\n");

function stop(code, text) {
  console.error(text);
  process.exit(code);
}

if (typeof WebSocket !== "function" || typeof fetch !== "function") {
  stop(2, `Node 22 이상이 필요하다 (지금 ${process.version}). 내장 WebSocket 과 fetch 를 쓴다.`);
}

let port = null;
let pick = null;
let list = false;
let expr = null;
const args = process.argv.slice(2);
for (let i = 0; i < args.length; i += 1) {
  const arg = args[i];
  if (arg === "--help" || arg === "-h") {
    console.log(USAGE);
    process.exit(0);
  } else if (arg === "--list") {
    list = true;
  } else if (arg === "--port" || arg === "--page") {
    i += 1;
    if (args[i] === undefined) stop(2, `${arg} 뒤에 값이 없다.\n${USAGE}`);
    if (arg === "--port") port = args[i];
    else pick = args[i];
  } else if (/^--[a-z]/.test(arg)) {
    stop(2, `모르는 옵션이다: ${arg}\n${USAGE}`);
  } else if (expr === null) {
    expr = arg;
  } else {
    stop(2, `식은 하나만 준다.\n${USAGE}`);
  }
}
if (port !== null && !/^\d+$/.test(port)) stop(2, `--port 는 숫자다: ${port}`);
if (list === (expr !== null)) stop(2, USAGE);

// 다른 주소로 넘기는 답(30x)은 따라가지 않는다. 이 스크립트가 부르는 곳은 이 컴퓨터의 포트뿐이어야 한다.
async function getJson(fromPort, path) {
  const response = await fetch(`http://localhost:${fromPort}${path}`, { signal: AbortSignal.timeout(5000), redirect: "manual" });
  if (response.status >= 300 && response.status < 400) throw new Error(`다른 주소로 넘기는 답 ${response.status}`);
  return JSON.parse(await response.text());
}

// 포트를 받지 않았으면 9222 로 가기 전에 기기 목록을 본다. 프록시에 -s 로 시뮬레이터를 붙이면
// 시뮬레이터가 9222 를 가져가고 USB 기기는 9223 으로 밀리므로, 같은 9222 가 띄운 방식에 따라 다른 화면이다.
if (port === null) {
  port = String(DEFAULT_PORT);
  let devices = null;
  try {
    devices = await getJson(DEVICES_PORT, "/json");
  } catch {
    // 프록시가 없거나 다른 포트 범위로 떠 있다. 아래 페이지 목록에서 알린다.
  }
  const row = (d) => `  ${d.url}  ${d.deviceName} (${d.deviceOSVersion})`;
  if (!Array.isArray(devices)) {
    console.error(`알림: 기기 목록(localhost:${DEVICES_PORT})을 읽지 못해 어느 대상인지 확인하지 못했다.`);
  } else if (devices.length === 0) {
    stop(5, [
      `프록시는 떠 있는데 붙은 대상이 없다 (localhost:${DEVICES_PORT} 이 [] 를 냈다).`,
      "실기기면 잠겼거나 USB 가 끊겼고, 시뮬레이터면 다시 부팅되어 소켓 경로가 바뀌었다.",
      "  node scripts/ios_targets.mjs   지금 붙일 수 있는 대상을 다시 본다",
    ].join("\n"));
  } else if (devices.length > 1) {
    stop(3, [
      `대상이 ${devices.length}개 붙어 있어 고르지 않고 멈춘다.`,
      ...devices.map(row),
      "SIMULATOR 행은 프록시에 -s 로 준 소켓의 시뮬레이터이고, 첫 포트를 가져가 USB 기기를 한 칸 민다.",
      "어느 대상에 그 페이지가 떠 있는지 사용자에게 확인한 뒤 --port <포트> 로 준다.",
    ].join("\n"));
  } else if (!String(devices[0].url).endsWith(`:${DEFAULT_PORT}`)) {
    stop(5, [
      `붙은 대상이 하나인데 ${DEFAULT_PORT} 가 아닌 포트에 있다.`,
      row(devices[0]),
      "시뮬레이터와 함께 붙었던 기기는 시뮬레이터가 사라져도 밀린 포트를 그대로 쓴다.",
      "보려던 대상이 이것이 맞으면 --port 로 그 포트를 준다. 시뮬레이터를 보려던 것이면 프록시를 새 소켓으로 다시 띄운다.",
    ].join("\n"));
  } else {
    console.error(`대상: ${devices[0].deviceName} (${devices[0].deviceOSVersion}) ${devices[0].url}`);
  }
} else {
  console.error(`대상: localhost:${port} (--port 로 받았다)`);
}

// 같은 포트에 adb forward 가 걸려 있으면 localhost 요청은 Android Chrome 이 받는다. 페이지 목록의 모양이
// 같아 목록만으로는 가릴 수 없다. Chrome 은 /json/version 에서 자기를 밝히고, WebKit 프록시는 이 경로가 없다.
let version = null;
try {
  version = await getJson(port, "/json/version");
} catch {
  // 404 나 JSON 이 아닌 답이면 프록시로 본다.
}
const browser = String(version?.Browser ?? "");
const named = version?.["Android-Package"] ?? (/Chrome\//.test(browser) ? browser : null);
if (named) {
  stop(4, [
    `localhost:${port} 는 WebKit 프록시가 아니다. 스스로 ${named} 라고 밝혔다.`,
    "여기서 읽는 값은 Android 나 데스크톱 Chrome 의 탭에서 나온 것이라 멈춘다.",
    "대개 지난 세션이 남긴 adb forward 가 같은 포트를 잡고 있다.",
    `  lsof -nP -iTCP:${port} -sTCP:LISTEN   듣는 프로세스가 둘이면 포트가 겹쳤다`,
    "  adb forward --list                 남은 forward 를 찾는다",
    `  adb forward --remove tcp:${port}      이번 세션이 건 것이 아니면 사용자에게 묻고 지운 뒤 다시 실행한다`,
  ].join("\n"));
}

let pages = null;
try {
  pages = await getJson(port, "/json");
} catch (error) {
  stop(5, [
    `페이지 목록(localhost:${port}/json)에 닿지 못했다 (${error?.cause?.code ?? (error?.name === "Error" ? error.message : error?.name) ?? error}).`,
    "프록시가 떠 있는지, 대상이 아직 붙어 있는지 본다.",
    `  curl -s http://localhost:${DEVICES_PORT}/json   [] 면 프록시는 떠 있고 대상이 없다`,
    "  node scripts/ios_targets.mjs         지금 붙일 수 있는 대상",
  ].join("\n"));
}
if (!Array.isArray(pages)) stop(5, `localhost:${port}/json 의 답이 페이지 목록이 아니다.`);
pages = pages.filter((p) => p?.webSocketDebuggerUrl);
if (pages.length === 0) {
  stop(5, [
    `localhost:${port} 에 검사할 수 있는 페이지가 없다.`,
    "그 기기에서(시뮬레이터면 그 안의 설정 앱에서) 설정 → 앱 → Safari → 고급 → 웹 인스펙터를 켜고(옛 버전은 「앱」 없이 설정 → Safari),",
    "탭이나 검사가 허용된 웹뷰를 연다. 이미 그렇다면 이 포트가 보려던 대상인지 기기 목록을 다시 읽는다.",
  ].join("\n"));
}

// 확장 프로그램의 배경 페이지도 검사 대상으로 잡히지만 보려던 페이지인 일은 드물다.
const isExtension = (p) => String(p.url ?? "").startsWith("safari-web-extension://");
const show = (p) =>
  `  ${pages.indexOf(p)}  app ${p.appId ?? "?"}  ${p.title || "(제목 없음)"}\n     ${p.url || "(주소 없음)"}` +
  (isExtension(p) ? "  [확장 프로그램의 배경 페이지]" : "");
const table = (rows) => rows.map(show).join("\n");

if (list) {
  console.error(`localhost:${port} 의 페이지 ${pages.length}개`);
  console.log(table(pages));
  process.exit(0);
}

let found;
if (pick === null) found = pages.filter((p) => !isExtension(p));
else if (/^\d+$/.test(pick)) found = pages[Number(pick)] ? [pages[Number(pick)]] : [];
else found = pages.filter((p) => String(p.url ?? "").includes(pick) || String(p.title ?? "").includes(pick));

if (found.length === 0) {
  stop(5, `${pick === null ? "확장 프로그램의 배경 페이지 말고는 페이지가 없다." : `"${pick}" 에 맞는 페이지가 없다.`}\n${table(pages)}`);
}
if (found.length > 1) {
  stop(3, [
    `${pick === null ? "" : `"${pick}" 에 맞는 `}페이지가 ${found.length}개라 고르지 않고 멈춘다.`,
    table(found),
    "어느 것인지 가릴 수 없으면 이 목록을 사용자에게 보이고 묻는다. 정해지면 --page 에 번호나 더 좁은 말을 준다.",
  ].join("\n"));
}

const page = found[0];
console.error(`페이지: ${page.title || "(제목 없음)"} ${page.url || ""}`);
if (!page.url || page.url.startsWith("data:") || page.url === "about:blank") {
  console.error([
    "경고: 이 페이지는 실제 주소를 열지 못했다. 기기의 Safari 가 개발 서버에 닿지 못하면 이렇게 된다.",
    "아래 값은 오류 화면이나 빈 화면에서 읽은 것이다. 기기가 열 수 있는 주소로 다시 연 뒤에 잰다.",
  ].join("\n"));
}

let address = null;
try {
  address = new URL(page.webSocketDebuggerUrl);
} catch {
  stop(4, `페이지의 디버그 주소를 읽을 수 없다: ${page.webSocketDebuggerUrl}`);
}
if (!["localhost", "127.0.0.1", "[::1]"].includes(address.hostname)) {
  stop(4, `페이지의 디버그 주소가 이 컴퓨터 밖을 가리켜 붙지 않는다: ${address.host}`);
}

// 요즘 WebKit 은 페이지의 JS 컨텍스트를 하위 타깃에 둔다. 맨 위 연결에는 Target 도메인만 있어
// Runtime.evaluate 를 그대로 보내면 'Runtime' domain was not found 가 온다. 그래서 Target.targetCreated 로
// 타깃을 받은 뒤 Target.sendMessageToTarget 으로 감싸 보내고, 답은 Target.dispatchMessageFromTarget 으로 받는다.
const socket = new WebSocket(address.href);
let outerId = 0;
let innerId = 0;
let targetId = null;
let evalId = null;
let done = false;

function send(method, params = {}) {
  outerId += 1;
  socket.send(JSON.stringify({ id: outerId, method, params }));
}

function sendToTarget(method, params = {}) {
  innerId += 1;
  send("Target.sendMessageToTarget", { targetId, message: JSON.stringify({ id: innerId, method, params }) });
  return innerId;
}

const timer = setTimeout(() => {
  stop(6, [
    `${WAIT_MS / 1000}초 안에 답이 없다. 연결이 됐다는 것만으로는 붙은 곳이 WebKit 프록시라는 증거가 못 된다.`,
    "Chrome 의 디버그 포트도 연결은 받고 Target.targetCreated 를 보내지 않는다. 이 순서로 가린다.",
    `  1. 다른 것이 답했다. lsof -nP -iTCP:${port} -sTCP:LISTEN 에 듣는 프로세스가 둘이면 포트가 겹쳤다`,
    "  2. 실기기에서 그 탭이 뒤로 갔거나 화면이 잠겼다 (시뮬레이터에서는 생기지 않는다)",
    "  3. 목록을 본 뒤에 탭이 닫혔거나 다른 주소로 갔다. --list 를 다시 본다",
    "앞의 것을 지우기 전에는 뒤의 것을 원인으로 삼지 않는다. references/ios.md 의 「증상별로 볼 것」을 본다.",
  ].join("\n"));
}, WAIT_MS);

socket.addEventListener("open", () => {
  // Target.targetCreated 가 저절로 오지 않을 때를 위해 한 번 건드린다.
  setTimeout(() => {
    if (targetId === null && socket.readyState === WebSocket.OPEN) send("Inspector.enable");
  }, 1500);
});

socket.addEventListener("error", (event) => {
  if (!done) stop(5, `페이지의 디버그 주소에 붙지 못했다 (${event.message || "WebSocket 오류"}). 탭이 닫혔을 수 있으니 --list 를 다시 본다.`);
});

socket.addEventListener("close", () => {
  if (!done) stop(5, "값이 오기 전에 연결이 끊겼다. --list 를 다시 보고 페이지를 다시 고른다.");
});

socket.addEventListener("message", (event) => {
  let message = null;
  try {
    message = JSON.parse(event.data);
  } catch {
    return;
  }
  if (message.method === "Target.targetCreated") {
    // 식은 한 번만 보낸다. 타깃이 또 오면(페이지가 이동하는 중의 임시 타깃, 워커) 다시 평가하지 않는다.
    // click() 처럼 페이지를 바꾸는 식이 두 번 실행되면 안 된다.
    const info = message.params?.targetInfo ?? {};
    if (evalId !== null || !info.targetId) return;
    if ((info.type && info.type !== "page") || info.isProvisional) return;
    targetId = info.targetId;
    sendToTarget("Runtime.enable");
    evalId = sendToTarget("Runtime.evaluate", { expression: expr, returnByValue: true, includeCommandLineAPI: true });
    return;
  }
  if (message.method !== "Target.dispatchMessageFromTarget") return;
  let reply = null;
  try {
    reply = JSON.parse(message.params.message);
  } catch {
    return;
  }
  if (reply.id !== evalId) return;
  clearTimeout(timer);
  if (reply.error) stop(7, `프로토콜 오류: ${JSON.stringify(reply.error)}`);
  const body = reply.result ?? {};
  const result = body.result ?? body;
  if (body.wasThrown || body.exceptionDetails) {
    stop(7, `식이 예외를 던졌다: ${result.description ?? JSON.stringify(result)}`);
  }
  let text = JSON.stringify(result, null, 2);
  if (typeof result.value === "string") text = result.value;
  else if (result.value !== undefined) text = JSON.stringify(result.value, null, 2);
  done = true;
  socket.close();
  process.stdout.write(`${text}\n`, () => process.exit(0));
});
