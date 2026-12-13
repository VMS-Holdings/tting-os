#!/usr/bin/env bash
# OS 차이(cfg(target_os · unix · windows))는 platform 크레이트 밖에서 쓰지 않는다 (설계서 01 §7 규칙 1).
# 어쩔 수 없는 자리는 같은 줄에 `cfg-allow: <이유>` 를 적는다.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
hits="$(grep -rnE 'cfg!?\((not\()?(any\()?(target_os|unix|windows)' "$root/src" --include='*.rs' \
  | grep -v "^$root/src/modules/platform/" \
  | grep -v 'cfg-allow:' || true)"
if [ -n "$hits" ]; then
  echo "OS 분기는 tting-os-platform 에만 둡니다:" >&2
  echo "$hits" | sed "s|$root/||" >&2
  exit 1
fi
echo "check-cfg ok"
