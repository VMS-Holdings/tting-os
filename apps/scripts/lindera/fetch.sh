#!/usr/bin/env bash
# Lindera 사전(ko-dic · IPADIC · Jieba)을 lindera 릴리스에서 받아 dicts.lock 의 SHA-256 으로 확인하고 풀어 둔다.
#   bash scripts/lindera/fetch.sh [dest]   (기본: apps/.cache/lindera-dicts)
# 앱 묶기(사전은 앱 자원 `lindera/`) · CI 시험 · 개발 실행이 쓴다. app-server 는 사전을 바이너리에 넣지 않고 이 폴더에서 연다.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
apps="$(cd "$here/../.." && pwd)"
dest="${1:-$apps/.cache/lindera-dicts}"
mkdir -p "$dest"
grep -v '^#' "$here/dicts.lock" | while read -r want asset; do
  [ -n "$asset" ] || continue
  name="${asset%-*}"
  version="${asset##*-}"; version="${version%.zip}"
  if [ -f "$dest/$name/metadata.json" ] && [ "$(cat "$dest/$name/.sha256" 2>/dev/null)" = "$want" ]; then
    echo "$name ok"; continue
  fi
  tmp="$(mktemp -d)"
  curl -fsSL "https://github.com/lindera/lindera/releases/download/v$version/$asset" -o "$tmp/$asset"
  if command -v sha256sum >/dev/null; then got="$(sha256sum "$tmp/$asset" | awk '{print $1}')"; else got="$(shasum -a 256 "$tmp/$asset" | awk '{print $1}')"; fi
  [ "$got" = "$want" ] || { echo "dictionary SHA-256 mismatch: $asset" >&2; exit 1; }
  rm -rf "${dest:?}/$name"
  unzip -q "$tmp/$asset" -d "$dest"
  echo "$want" > "$dest/$name/.sha256"
  rm -rf "$tmp"
  echo "$name → $dest/$name"
done
