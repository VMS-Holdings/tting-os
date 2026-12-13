#!/usr/bin/env bash
# 다음 앱 버전 (설계서 08 §6): 원격 태그 app-v0.1.* 중 가장 큰 N 에 1을 더한 0.1.<N+1>. 태그가 없으면 0.1.1.
#   bash scripts/version.sh
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
tags="$(git -C "$root" ls-remote --tags origin 'refs/tags/app-v0.1.*' 2>/dev/null | sed -n 's#.*refs/tags/app-v0\.1\.\([0-9][0-9]*\)$#\1#p' || true)"
if [ -z "$tags" ]; then
  tags="$(git -C "$root" tag -l 'app-v0.1.*' | sed -n 's#^app-v0\.1\.\([0-9][0-9]*\)$#\1#p' || true)"
fi
n="$(printf '%s\n' $tags | sort -n | tail -1)"
echo "0.1.$(( ${n:-0} + 1 ))"
