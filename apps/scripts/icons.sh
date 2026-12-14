#!/usr/bin/env bash
# 앱 아이콘을 tting-client 에서 다시 가져와 OS 별 아이콘을 만든다.
#   bash scripts/icons.sh <tting-client 경로>
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
tc="${1:?usage: icons.sh <tting-client path>}"
git -C "$tc" fetch -q origin main
commit="$(git -C "$tc" rev-parse --short=9 origin/main)"
git -C "$tc" show origin/main:apps/mobile/assets/icon.png > "$root/assets/brand/icon.png"
printf 'source: tting-client apps/mobile/assets/icon.png\ncommit: %s (origin/main)\ncopied: %s\nupdate: bash scripts/icons.sh <tting-client 경로>\n' \
  "$commit" "$(date +%F)" > "$root/assets/brand/SOURCE"
(cd "$root/src/apps/desktop" && pnpm tauri icon ../../../assets/brand/icon.png -o src-tauri/icons)
rm -rf "$root/src/apps/desktop/src-tauri/icons/android" "$root/src/apps/desktop/src-tauri/icons/ios"
echo "icons from tting-client $commit"
