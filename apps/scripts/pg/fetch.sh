#!/usr/bin/env bash
# 사이드카 받기: 릴리스에서 받아 sidecars.lock 의 SHA-256 으로 확인하고 풀어 둔다.
#   bash scripts/pg/fetch.sh [target triple] [dest]   (기본: 이 컴퓨터, apps/.cache/pg)
# 앱 묶기(tauri.bundle.conf.json) · CI 시험 · 개발 실행이 쓴다. SHA-256 이 다르면 실패한다.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
apps="$(cd "$here/../.." && pwd)"
# shellcheck source=versions.sh
source "$here/versions.sh"
triple="${1:-${TAURI_ENV_TARGET_TRIPLE:-$(rustc -vV | sed -n 's/^host: //p')}}"
dest="${2:-$apps/.cache/pg}"
asset="tting-os-pg-$PG_VERSION-$PGVECTOR_VERSION-$triple.tar.gz"
want="$(awk -v a="$asset" '$2==a {print $1}' "$apps/scripts/sidecars.lock")"
[ -n "$want" ] || { echo "$asset is not in sidecars.lock" >&2; exit 1; }
if [ -f "$dest/pg/VERSION.json" ] && [ "$(cat "$dest/.sha256" 2>/dev/null)" = "$want" ]; then
  echo "pg sidecar ok ($dest)"; exit 0
fi
tmp="$(mktemp -d)"
url="https://github.com/VMS-Holdings/tting-os/releases/download/$SIDECAR_TAG/$asset"
curl -fsSL "$url" -o "$tmp/$asset"
if command -v sha256sum >/dev/null; then got="$(sha256sum "$tmp/$asset" | awk '{print $1}')"; else got="$(shasum -a 256 "$tmp/$asset" | awk '{print $1}')"; fi
[ "$got" = "$want" ] || { echo "sidecar SHA-256 mismatch: $asset" >&2; exit 1; }
rm -rf "$dest/pg"; mkdir -p "$dest"
tar -xzf "$tmp/$asset" -C "$dest"
echo "$want" > "$dest/.sha256"
echo "pg sidecar $PG_VERSION + pgvector $PGVECTOR_VERSION → $dest/pg"
