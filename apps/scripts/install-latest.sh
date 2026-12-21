#!/usr/bin/env bash
# 가장 새 릴리스를 받아 /Applications/tting-task-manager.app 에 설치한다. ~/Applications 에 깔린 것은 지운다.
#   make tting   (레포 루트)
#   curl -fsSL https://task-manager.tting.ai/install.sh | bash   (사이트가 이 파일을 복사해 낸다)
# curl 로 받은 앱에는 막힘 표시가 없어 공증 전이라도 macOS 가 막지 않는다.
# 데이터(~/.tting)는 건드리지 않는다. 돌고 있는 앱은 끄고 설치한 뒤 다시 연다.
set -euo pipefail

# 받다가 끊긴 스크립트가 앞부분만 돌지 않게 통째로 읽은 뒤에 시작한다
main() {
  repo="VMS-Holdings/tting-task-manager"
  dest="/Applications/tting-task-manager.app"
  stage="/Applications/.tting-task-manager.app.new"
  lock="/Applications/.tting-task-manager.install.lock"
  user_app="$HOME/Applications/tting-task-manager.app"

  [ "$(uname -s)-$(uname -m)" = "Darwin-arm64" ] || { echo "macOS (Apple Silicon) only" >&2; exit 1; }
  [ -w /Applications ] || { echo "no permission to write to /Applications; run this from an administrator account" >&2; exit 1; }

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
  running() { pgrep -f "^(/Applications|$HOME/Applications)/tting-task-manager\.app/Contents/MacOS/tting-task-manager-desktop"; }
  was_running=0
  if pids="$(running)"; then
    was_running=1
    # 「끝내기」(quit)는 답하던 에이전트까지 끝낸다. 종료 신호로 끄면 에이전트는 계속 돌고, 새 앱이 다시 붙는다
    # shellcheck disable=SC2086
    kill -TERM $pids 2>/dev/null || true
    for _ in $(seq 1 60); do running >/dev/null || break; sleep 1; done
    running >/dev/null && { echo "tting-task-manager is still running; quit it and run again" >&2; exit 1; }
  fi

  for a in "$user_app" "$dest"; do
    [ -e "$a" ] && rm -rf "$a" && echo "removed $a"
  done
  mv "$stage" "$dest"

  installed="$("$dest/Contents/MacOS/tting-task-manager" --version | awk '{print $2}')"
  [ "$installed" = "$ver" ] || { echo "installed $installed, expected $ver" >&2; exit 1; }
  echo "installed $dest ($installed)"
  if [ "$was_running" = 1 ]; then
    open -g -a "$dest"
  else
    # 이름으로 여는 것(open -a)은 갓 옮긴 앱이 macOS 의 앱 목록에 오르기 전이라 못 찾는다
    echo "open it from Applications, or run: open $dest"
  fi
}

main
