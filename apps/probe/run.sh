#!/usr/bin/env bash
# 임시: 진짜 데스크톱 앱을 켜 창에서 확인한다
set -u
cd "$(dirname "$0")/.."; apps="$PWD"; win=0; [ "${RUNNER_OS:-}" = Windows ] && win=1
D="${RUNNER_TEMP:-/tmp}/probe"; mkdir -p "$D/home"; 
p() { if [ $win = 1 ]; then cygpath -w "$1"; else echo "$1"; fi; }
printf 'language: en\ntting: { api_url: "http://127.0.0.1:9", mcp_url: "http://127.0.0.1:9" }\nworkspaces: [{ name: acme }]\nmodels: { conversation: claude-opus-5-5, judge: claude-opus-5-5, batch: claude-opus-5-5 }\nports: { app: 7990 }\nautostart: false\ntelemetry: { crash_reports: false, usage: false }\nassistant: { call: { enabled: false }, desktop: { enabled: false } }\n' > "$D/home/config.yml"
export TTING_HOME="$(p "$D/home")" TTING_TASK_MANAGER_APPS_HOME="$(p "$apps")" TTING_TASK_MANAGER_NO_LOOPS=1 PROBE_DIR="$(p "$D")"
ext=""; [ $win = 1 ] && ext=.exe
case "${RUNNER_OS:-}" in
  Windows) export PROBE_DRAG="powershell -ExecutionPolicy Bypass -File $(p "$apps/probe/drag.ps1")" PROBE_SHOT="powershell -ExecutionPolicy Bypass -File $(p "$apps/probe/shot.ps1")" ;;
  macOS) defaults delete NSGlobalDomain NSAppSleepDisabled 2>/dev/null; echo "NSAppSleepDisabled: $(defaults read NSGlobalDomain NSAppSleepDisabled 2>&1 | tail -1)"; [ -n "${PROBE_BIN:-}" ] && cp "$PROBE_BIN"/drag "$D/" || { swiftc -o "$D/drag" probe/drag.swift; }; export PROBE_COVER="$D/cover" PROBE_DRAG="$D/drag" PROBE_SHOT="screencapture -x" PROBE_POINTS=1 ;;
  Linux) export PROBE_DRAG="bash $apps/probe/drag.sh" PROBE_SHOT="import -window root" ;;
esac
bin="${PROBE_BIN:-$apps/target/debug}/tting-task-manager-desktop$ext"
go() { "$bin" > "$D/stage$1.log" 2>&1 & pid=$!; for _ in $(seq 120); do kill -0 $pid 2>/dev/null || break; sleep 1; done; if kill -0 $pid 2>/dev/null; then echo "stage $1: did not end"; kill -9 $pid; else wait $pid; echo "stage $1: exit $?"; fi; sleep 3; }
for st in ${PROBE_STAGES:-all}; do PROBE_STAGE=$st go $st; done
echo "=== out"; cat "$D/out.log"; for st in ${PROBE_STAGES:-all}; do echo "=== $st tail"; tail -12 "$D/stage$st.log" | cut -c1-300; done; echo "=== server"; tail -15 "$D/home/logs/tting-task-manager-app-server.log" 2>/dev/null | cut -c1-300
