#!/usr/bin/env node
// ios_webkit_debug_proxy 로 붙일 수 있는 대상(USB 로 꽂힌 기기, 부팅된 시뮬레이터)을 나열하고
// 대상마다 프록시를 띄울 명령을 낸다. 읽기만 하고 아무것도 띄우거나 바꾸지 않는다.
//
//   node ios_targets.mjs
//
// 프록시는 시뮬레이터를 모두 이름 SIMULATOR, 버전 0.0.0 으로만 보여 주고 -s 로 받은 소켓에 붙는다.
// 그래서 어느 소켓이 어느 시뮬레이터인지는 프록시를 띄우기 전에 여기서 짝지어 둔다.
//
// 종료 코드
//   0  대상이 하나이고 붙일 수 있다
//   3  대상이 둘 이상이다. 목록을 사용자에게 보이고 묻는다. Safari 를 연 적이 없어 소켓이 없는 시뮬레이터도 센다
//   5  대상이 없다. 또는 하나뿐인데 소켓이 없는 시뮬레이터이거나, USB 기기를 확인할 명령(idevice_id)이 없어
//      그것뿐이라고 말할 수 없다

import { execFileSync } from "node:child_process";

// 명령이 없으면 null, 실행했는데 실패했거나 나온 것이 없으면 빈 글을 낸다.
function run(command, args) {
  try {
    return execFileSync(command, args, { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
  } catch (error) {
    if (error.code === "ENOENT") return null;
    return typeof error.stdout === "string" ? error.stdout : "";
  }
}

const words = (text) => text.trim().split(/\s+/);
const rows = (text) => (text ?? "").split("\n").filter((line) => line.trim());

function usbDevices() {
  const listed = run("idevice_id", ["-l"]);
  if (listed === null) return null;
  const ask = (udid, key) => (run("ideviceinfo", ["-u", udid, "-k", key]) ?? "").trim();
  return [...new Set(rows(listed).map((line) => line.trim()))].map((udid) => ({
    kind: "기기",
    udid,
    name: ask(udid, "DeviceName") || "(이름 모름)",
    os: `iOS ${ask(udid, "ProductVersion") || "?"}`,
  }));
}

// 부팅된 시뮬레이터마다 그 시뮬레이터의 launchd_sim 이 webinspectord 소켓을 쥐고 있고,
// 그 프로세스의 환경 변수 SIMULATOR_UDID 가 소켓의 주인을 알려 준다.
// lsof 는 명령 이름을 아홉 글자로 잘라 launchd_s 로 보여 준다.
function simulatorSockets() {
  const sockets = new Map();
  for (const line of rows(run("lsof", ["-U"]))) {
    if (!line.startsWith("launchd_s") || !line.includes("webinspectord_sim")) continue;
    const columns = words(line);
    const mark = "SIMULATOR_UDID=";
    const owner = words(run("ps", ["eww", columns[1]]) ?? "").find((word) => word.startsWith(mark));
    if (owner && !sockets.has(owner.slice(mark.length))) sockets.set(owner.slice(mark.length), columns.at(-1));
  }
  return sockets;
}

let simctlWorked = true;

function simulators() {
  const sockets = simulatorSockets();
  const found = [];
  try {
    const booted = JSON.parse(run("xcrun", ["simctl", "list", "devices", "booted", "-j"]) ?? "").devices;
    for (const [runtime, devices] of Object.entries(booted)) {
      const version = /SimRuntime\.([A-Za-z]+)-([\d-]+)$/.exec(runtime);
      const os = version ? `${version[1]} ${version[2].replaceAll("-", ".")}` : runtime;
      for (const device of devices) {
        found.push({ kind: "시뮬레이터", udid: device.udid, name: device.name, os, socket: sockets.get(device.udid) ?? null });
      }
    }
  } catch {
    // simctl 을 쓸 수 없으면 이름은 모르는 채로 소켓에서 찾은 것만 낸다.
    simctlWorked = false;
  }
  for (const [udid, socket] of sockets) {
    if (!found.some((sim) => sim.udid === udid)) found.push({ kind: "시뮬레이터", udid, name: "(이름 모름)", os: "버전 모름", socket });
  }
  return found;
}

const devices = usbDevices();
const targets = [...(devices ?? []), ...simulators()];
const lines = [`찾은 대상 ${targets.length}개`];

targets.forEach((target, index) => {
  lines.push(`  ${index + 1}. ${target.kind}  ${target.name} (${target.os})`);
  lines.push(`     udid ${target.udid}`);
  if (target.kind === "기기") {
    // UDID 로 못 박으면 시뮬레이터와 다른 폰이 함께 붙지 않는다.
    lines.push(`     명령 ios_webkit_debug_proxy -c null:9221,${target.udid}:9222`);
  } else if (target.socket) {
    lines.push(`     소켓 ${target.socket}`);
    lines.push(`     명령 ios_webkit_debug_proxy -s unix:${target.socket} -c null:9221,:9222-9322`);
  } else {
    lines.push("     소켓 없음. 이 시뮬레이터에서 Safari 를 한 번 연 뒤 다시 실행한다");
  }
});

if (devices === null) {
  lines.push("", "USB 기기는 확인하지 못했다. idevice_id 명령이 없다 (brew install ios-webkit-debug-proxy 로 함께 깔린다).");
}
if (!simctlWorked) {
  lines.push("", "알림: xcrun simctl 이 실행되지 않아 시뮬레이터는 소켓으로만 찾았다. Xcode 가 없는 컴퓨터면 시뮬레이터도 없다.");
}

let code = 0;
if (targets.length > 1) {
  code = 3;
  lines.push("", "대상이 둘 이상이다. 이 목록을 사용자에게 보이고 그 페이지가 떠 있는(띄울) 대상을 물은 뒤, 그 대상의 명령만 쓴다.");
} else if (targets.length === 0 || devices === null) {
  code = 5;
  if (targets.length === 0) {
    lines.push(
      "",
      "기기는 USB 로 꽂고 잠금을 푼 뒤 기기에 뜨는 신뢰 확인을 받아들인다. idevice_id -l 에 UDID 가 나오면 된 것이다.",
      "시뮬레이터는 부팅한 뒤 그 안에서 Safari 를 한 번 연다.",
    );
  }
} else if (targets[0].kind === "시뮬레이터" && !targets[0].socket) {
  code = 5;
  lines.push("", "대상이 하나인데 아직 붙일 수 없다. 이 시뮬레이터에서 Safari 를 한 번 연 뒤 다시 실행한다.");
} else {
  lines.push("", "대상이 하나라 물을 것이 없다. 이름을 밝히고 이 명령으로 붙는다.");
}

if (targets.some((target) => target.kind === "기기" || target.socket)) {
  lines.push("프록시를 띄운 뒤 curl -s http://localhost:9221/json 으로 대상마다의 포트를 읽는다.");
}
if (targets.some((target) => target.socket)) {
  lines.push("시뮬레이터 명령에는 꽂혀 있는 기기도 함께 붙는다. 그때 시뮬레이터가 9222, 기기가 9223 이다.");
}

console.log(lines.join("\n"));
process.exitCode = code;
