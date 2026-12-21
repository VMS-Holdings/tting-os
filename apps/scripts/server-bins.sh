#!/usr/bin/env bash
# Tauri externalBin 준비 (tauri.bundle.conf.json 의 beforeBuildCommand 가 부른다).
# 앱 서버(+ 에이전트 CLI 를 맡는 호스트) + CLI 를 release 로 빌드해 src/apps/desktop/src-tauri/binaries/<이름>-<target triple>[.exe] 로 둔다.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/src/apps/desktop/src-tauri/binaries"
triple="${TAURI_ENV_TARGET_TRIPLE:-$(rustc -vV | sed -n 's/^host: //p')}"
target="${CARGO_TARGET_DIR:-$root/target}"
ext=""
case "$triple" in *windows*) ext=".exe" ;; esac

echo "== server binaries ${TTING_TASK_MANAGER_VERSION:-dev} ($triple)"
cargo build --release --manifest-path "$root/Cargo.toml" --target "$triple" \
  -p tting-task-manager-app-server -p tting-task-manager-cli
mkdir -p "$out"
for bin in tting-task-manager-app-server tting-task-manager-cli-host tting-task-manager; do
  src="$target/$triple/release/$bin$ext"
  cp "$src" "$out/$bin-$triple$ext"
  chmod 755 "$out/$bin-$triple$ext"
done
ls -la "$out"
