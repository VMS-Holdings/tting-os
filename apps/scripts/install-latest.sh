#!/usr/bin/env bash
# 가장 새 릴리스를 받아 /Applications/ttingOS.app 에 설치하고, 옛 이름(tting-os.app)의 앱과 로그인 항목을 지운다.
#   make tting   (레포 루트)
# 데이터(~/.tting)는 건드리지 않는다. 돌고 있는 앱은 끄고 설치한 뒤 다시 연다.
set -euo pipefail

repo="VMS-Holdings/tting-os"
dest="/Applications/ttingOS.app"
stage="/Applications/.ttingOS.app.new"
lock="/Applications/.ttingOS.install.lock"
old_apps=("/Applications/tting-os.app" "$HOME/Applications/tting-os.app" "$HOME/Applications/ttingOS.app")
old_login="$HOME/Library/LaunchAgents/tting-os.plist"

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
echo "== ttingOS $ver"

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
running() { pgrep -f "^(/Applications|$HOME/Applications)/(ttingOS|tting-os)\.app/Contents/MacOS/tting-os-desktop" >/dev/null; }
was_running=0
if running; then
  was_running=1
  osascript -e 'tell application id "ai.tting.os" to quit' >/dev/null 2>&1 || true
  for _ in $(seq 1 60); do running || break; sleep 1; done
  running && { echo "ttingOS is still running; quit it and run again" >&2; exit 1; }
fi

for a in "${old_apps[@]}" "$dest"; do
  [ -e "$a" ] && rm -rf "$a" && echo "removed $a"
done
mv "$stage" "$dest"

# 옛 이름의 로그인 항목. 로그인할 때 열기를 켜 두었으면 앱이 켜질 때 새 이름으로 다시 건다
if [ -f "$old_login" ]; then
  launchctl bootout "gui/$(id -u)" "$old_login" >/dev/null 2>&1 || true
  rm -f "$old_login" && echo "removed $old_login"
fi

installed="$("$dest/Contents/MacOS/tting-os" --version | awk '{print $2}')"
[ "$installed" = "$ver" ] || { echo "installed $installed, expected $ver" >&2; exit 1; }
echo "installed $dest ($installed)"
if [ "$was_running" = 1 ]; then
  open -g -a "$dest"
fi
