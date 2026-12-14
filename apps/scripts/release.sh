#!/usr/bin/env bash
# 로컬 macOS arm64 에서 앱을 빌드해 app-v0.1.<N+1> 로 릴리스한다. 릴리스는 이 스크립트로만 낸다.
#   bash apps/scripts/release.sh            # 다음 번호로 빌드 · 태그 · 릴리스
#   bash apps/scripts/release.sh --dry-run  # 빌드만 하고 올리지 않는다
# 조건: origin/main 과 같은 깨끗한 main, 업데이터 서명 키 .keys/updater.key (git 무시, TTING_OS_UPDATER_KEY 로 바꿀 수 있다).
# 서명: 키체인에 "tting-os local signing" 인증서가 있으면 그걸로(서명이 안 바뀌어 업데이트 뒤 키체인 허락 창이 안 뜬다), 없으면 ad-hoc(-).
# Developer ID 가 생기면 APPLE_SIGNING_IDENTITY · APPLE_API_ISSUER · APPLE_API_KEY · APPLE_API_KEY_PATH 를 주면 Tauri 가 서명 · 공증한다.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
apps="$(cd "$here/.." && pwd)"
repo="$(cd "$apps/.." && pwd)"
dry=0
[ "${1:-}" = "--dry-run" ] && dry=1

[ "$(uname -s)-$(uname -m)" = "Darwin-arm64" ] || { echo "release runs on macOS arm64 only" >&2; exit 1; }
key="${TTING_OS_UPDATER_KEY:-$repo/.keys/updater.key}"
[ -f "$key" ] || { echo "updater signing key not found: $key" >&2; exit 1; }

cd "$repo"
git fetch -q origin main --tags
if [ "$dry" = 0 ]; then
  [ "$(git rev-parse --abbrev-ref HEAD)" = main ] || { echo "release from main only" >&2; exit 1; }
  [ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "uncommitted changes" >&2; exit 1; }
  [ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || { echo "HEAD differs from origin/main (git pull)" >&2; exit 1; }
fi

ver="$(bash "$apps/scripts/version.sh")"
tag="app-v$ver"
echo "== tting-os $ver (macos-arm64)"

# 버전은 태그가 정본이다 — 빌드할 때만 써 넣고 끝나면 되돌린다
restore() { git -C "$repo" checkout -q -- apps/Cargo.toml apps/Cargo.lock apps/src/apps/desktop/package.json 2>/dev/null || true; }
trap restore EXIT
sed -i '' "s/^version = \"0.1.0\"/version = \"$ver\"/" "$apps/Cargo.toml"
node -e 'const f=process.argv[1];const fs=require("fs");const j=JSON.parse(fs.readFileSync(f));j.version=process.argv[2];fs.writeFileSync(f,JSON.stringify(j,null,2)+"\n")' \
  "$apps/src/apps/desktop/package.json" "$ver"

(cd "$apps" && pnpm install --frozen-lockfile >/dev/null)
# 앱 자원 lindera/ 에 싣는 형태소 사전 (이미 받았으면 SHA-256 만 맞춰 본다)
bash "$apps/scripts/lindera/fetch.sh"
export TTING_OS_VERSION="$ver"
export TAURI_SIGNING_PRIVATE_KEY="$(cat "$key")"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
local_id="tting-os local signing"
if [ -z "${APPLE_SIGNING_IDENTITY:-}" ] && security find-identity -v -p codesigning | grep -q "\"$local_id\""; then
  APPLE_SIGNING_IDENTITY="$local_id"
fi
export APPLE_SIGNING_IDENTITY="${APPLE_SIGNING_IDENTITY:--}"
echo "signing identity: $APPLE_SIGNING_IDENTITY"
(cd "$apps/src/apps/desktop" && pnpm tauri build --target aarch64-apple-darwin \
  --config src-tauri/tauri.bundle.conf.json --config "{\"version\":\"$ver\"}" --bundles app,dmg)

b="$apps/target/aarch64-apple-darwin/release/bundle"
out="$apps/dist/release/$ver"
rm -rf "$out" && mkdir -p "$out"
cp "$b"/dmg/*.dmg "$out/"
cp "$b/macos/tting-os.app.tar.gz" "$out/tting-os_${ver}_aarch64.app.tar.gz"
cp "$b/macos/tting-os.app.tar.gz.sig" "$out/tting-os_${ver}_aarch64.app.tar.gz.sig"
app="$b/macos/tting-os.app"
got="$("$app/Contents/MacOS/tting-os" --version | awk '{print $2}')"
[ "$got" = "$ver" ] || { echo "CLI version $got != $ver" >&2; exit 1; }
[ -x "$app/Contents/Resources/pg/bin/postgres" ] || { echo "bundle has no embedded Postgres" >&2; exit 1; }
for d in lindera-ko-dic lindera-ipadic lindera-jieba; do
  [ -f "$app/Contents/Resources/lindera/$d/metadata.json" ] || { echo "bundle has no $d dictionary" >&2; exit 1; }
done
grep -q "mecab-ipadic" "$app/Contents/Resources/licenses/THIRD-PARTY-NOTICES.txt" \
  || { echo "bundle has no third-party notices" >&2; exit 1; }
codesign --verify --deep --strict "$app" || { echo "codesign verification failed" >&2; exit 1; }
codesign -dv "$app" 2>&1 | grep -E '^(Signature|Authority|TeamIdentifier)=' | head -3
if [ "$APPLE_SIGNING_IDENTITY" != "-" ]; then
  for f in "$app"/Contents/MacOS/*; do
    codesign -dr - "$f" 2>&1 | grep -q "certificate leaf" || { echo "$f is not signed with $APPLE_SIGNING_IDENTITY" >&2; exit 1; }
  done
fi
langs="$(jq -r '.required | join(",")' "$apps/locales/languages.json")"
got_langs="$(plutil -extract CFBundleLocalizations json -o - "$app/Contents/Info.plist" | jq -r 'join(",")')"
[ "$got_langs" = "$langs" ] || { echo "CFBundleLocalizations $got_langs != $langs" >&2; exit 1; }
for l in $(echo "$langs" | tr , ' '); do
  [ -f "$app/Contents/Resources/$l.lproj/InfoPlist.strings" ] || { echo "missing $l.lproj/InfoPlist.strings" >&2; exit 1; }
done

base="https://github.com/VMS-Holdings/tting-os/releases/download/$tag"
upd="tting-os_${ver}_aarch64.app.tar.gz"
jq -n --arg v "$ver" --arg now "$(date -u +%Y-%m-%dT%H:%M:%SZ)" --arg url "$base/$upd" --arg sig "$(cat "$out/$upd.sig")" \
  '{version: $v, notes: "tting-os \($v)", pub_date: $now, platforms: {"darwin-aarch64": {signature: $sig, url: $url}}}' > "$out/latest.json"
(cd "$out" && for f in *.dmg *.app.tar.gz; do shasum -a 256 "$f" > "$f.sha256"; done)
ls -la "$out"

if [ "$dry" = 1 ]; then
  echo "dry-run: $out (not uploaded)"
  exit 0
fi
git tag "$tag" HEAD
git push -q origin "$tag"
gh release create "$tag" "$out"/* --title "tting-os $ver" --latest \
  --notes "tting-os $ver — macOS (Apple Silicon). Not notarized yet: on first launch macOS blocks it; open System Settings → Privacy & Security and click \"Open Anyway\"."
echo "released $tag"
