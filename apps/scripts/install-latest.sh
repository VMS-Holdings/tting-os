#!/usr/bin/env bash
# 가장 새 릴리스를 받아 /Applications/tting-task-manager.app 에 설치하고, 이름이 바뀌기 전의 앱과 그 로그인 항목을 지운다.
#   make tting   (레포 루트)
# 데이터(~/.tting)는 건드리지 않는다. 돌고 있는 앱은 끄고 설치한 뒤 다시 연다.
set -euo pipefail

repo="VMS-Holdings/tting-task-manager"
dest="/Applications/tting-task-manager.app"
stage="/Applications/.tting-task-manager.app.new"
lock="/Applications/.tting-task-manager.install.lock"
# 이름이 바뀌기 전의 앱: 0.1.48 까지의 이름과 그 뒤의 이름. 새 앱의 자리($dest)는 여기 넣지 않는다
old_names=(tting-os ttingOS) # keep-legacy-name
old_id="ai.tting.os" # keep-legacy-name
old_bin="tting-os-desktop" # keep-legacy-name
old_apps=("$HOME/Applications/tting-task-manager.app")
old_logins=()
for n in "${old_names[@]}"; do
  old_apps+=("/Applications/$n.app" "$HOME/Applications/$n.app")
  old_logins+=("$HOME/Library/LaunchAgents/$n.plist")
done

[ "$(uname -s)-$(uname -m)" = "Darwin-arm64" ] || { echo "macOS (Apple Silicon) only" >&2; exit 1; }

# 두 곳에서 같이 돌리면 같은 $stage 를 쓰고 끝날 때 서로의 것을 지운다. 앞 설치가 끝날 때까지 기다린다
waited=0
until shlock -f "$lock" -p $$; do
  [ "$waited" = 0 ] && echo "== waiting for another install to finish"
  waited=$((waited + 1))
  [ "$waited" -lt 600 ] || { echo "another install is still running ($lock)" >&2; exit 1; }
  sleep 1
done

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp" "$stage"; rm -f "$lock"' EXIT

latest="https://github.com/$repo/releases/latest/download/latest.json"
curl -fsSL "$latest" -o "$tmp/latest.json"
ver="$(plutil -extract version raw -o - "$tmp/latest.json")"
url="$(plutil -extract platforms.darwin-aarch64.url raw -o - "$tmp/latest.json")"
echo "== tting-task-manager $ver"

curl -fL --progress-bar "$url" -o "$tmp/app.tar.gz"
want="$(curl -fsSL "$url.sha256" | awk '{print $1}')"
got="$(shasum -a 256 "$tmp/app.tar.gz" | awk '{print $1}')"
[ "$want" = "$got" ] || { echo "SHA-256 mismatch: $got (want $want)" >&2; exit 1; }

mkdir "$tmp/x"
tar -xzf "$tmp/app.tar.gz" -C "$tmp/x"
new="$(find "$tmp/x" -maxdepth 1 -name '*.app' | head -1)"
[ -n "$new" ] || { echo "no app in $url" >&2; exit 1; }
# 번들 안에 파일을 쓰면 앱 관리 권한이 없는 터미널에서 막혀(Operation not permitted) 반쪽 앱이 남는다.
# 새 앱을 같은 볼륨의 임시 이름으로 통째로 옮겨 둔 뒤에야 옛 앱을 바꾼다.
xattr -dr com.apple.quarantine "$new" 2>/dev/null || true
rm -rf "$stage"
mv "$new" "$stage"

# 돌고 있으면 끈다 (창을 닫아도 트레이에 남아 있다)
# 경로로 시작하는 것만 본다: 명령줄에 이 경로 글자가 들어 있을 뿐인 셸까지 앱으로 보지 않게
# 앱 안 업데이트로 올린 앱은 옛 이름의 묶음 안에서 새 실행 파일로 돈다. 묶음 이름과 실행 파일 이름을 따로 맞춘다
app_names="tting-task-manager$(printf '|%s' "${old_names[@]}")"
running() { pgrep -f "^(/Applications|$HOME/Applications)/($app_names)\.app/Contents/MacOS/(tting-task-manager-desktop|$old_bin)" >/dev/null; }
was_running=0
if running; then
  was_running=1
  for id in ai.tting.task-manager "$old_id"; do
    lsappinfo list | grep -q "bundleID=\"$id\"" || continue
    osascript -e "tell application id \"$id\" to quit" >/dev/null 2>&1 || true
  done
  for _ in $(seq 1 60); do running || break; sleep 1; done
  running && { echo "tting-task-manager is still running; quit it and run again" >&2; exit 1; }
fi

for a in "${old_apps[@]}" "$dest"; do
  [ -e "$a" ] && rm -rf "$a" && echo "removed $a"
done
mv "$stage" "$dest"

# 옛 이름의 로그인 항목. 로그인할 때 열기를 켜 두었으면 앱이 켜질 때 새 이름으로 다시 건다
for login in "${old_logins[@]}"; do
  [ -f "$login" ] || continue
  launchctl bootout "gui/$(id -u)" "$login" >/dev/null 2>&1 || true
  rm -f "$login" && echo "removed $login"
done

installed="$("$dest/Contents/MacOS/tting-task-manager" --version | awk '{print $2}')"
[ "$installed" = "$ver" ] || { echo "installed $installed, expected $ver" >&2; exit 1; }
echo "installed $dest ($installed)"
if [ "$was_running" = 1 ]; then
  open -g -a "$dest"
fi
