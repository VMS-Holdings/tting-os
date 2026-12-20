#!/usr/bin/env bash
# 로컬 macOS arm64 에서 앱을 빌드해 app-v0.1.<N+1> 로 릴리스한다. 릴리스는 이 스크립트로만 낸다.
# 맥 판을 올린 뒤 GitHub Actions(app-release.yml)를 불러 같은 태그의 Windows x64 · Linux x64 판을 그 릴리스와 latest.json 에 싣는다.
#   bash apps/scripts/release.sh            # 다음 번호로 빌드 · 태그 · 릴리스
#   bash apps/scripts/release.sh --dry-run  # 빌드만 하고 올리지 않는다
# 조건: origin/main 과 같은 깨끗한 main, 업데이터 서명 키 .keys/updater.key (git 무시, TTING_TASK_MANAGER_UPDATER_KEY 로 바꿀 수 있다).
# 코드 서명은 ad-hoc(-) 하나다(Apple Silicon 실행 요건). 키체인을 건드리는 단계는 두지 않는다. 업데이터 서명은 파일 키(minisign)다.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
apps="$(cd "$here/.." && pwd)"
repo="$(cd "$apps/.." && pwd)"
dry=0
[ "${1:-}" = "--dry-run" ] && dry=1

[ "$(uname -s)-$(uname -m)" = "Darwin-arm64" ] || { echo "release runs on macOS arm64 only" >&2; exit 1; }
# 보이스 모드의 받아쓰기(whisper.cpp)를 빌드한다
command -v cmake >/dev/null || { echo "cmake not found (brew install cmake)" >&2; exit 1; }
key="${TTING_TASK_MANAGER_UPDATER_KEY:-$repo/.keys/updater.key}"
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
echo "== tting-task-manager $ver (macos-arm64)"

# 버전은 태그가 정본이다 — 빌드할 때만 써 넣고 끝나면 되돌린다
restore() { git -C "$repo" checkout -q -- apps/Cargo.toml apps/Cargo.lock apps/src/apps/desktop/package.json 2>/dev/null || true; }
trap restore EXIT
sed -i '' "s/^version = \"0.1.0\"/version = \"$ver\"/" "$apps/Cargo.toml"
node -e 'const f=process.argv[1];const fs=require("fs");const j=JSON.parse(fs.readFileSync(f));j.version=process.argv[2];fs.writeFileSync(f,JSON.stringify(j,null,2)+"\n")' \
  "$apps/src/apps/desktop/package.json" "$ver"

(cd "$apps" && pnpm install --frozen-lockfile >/dev/null)
# 앱 자원 lindera/ 에 싣는 형태소 사전 (이미 받았으면 SHA-256 만 맞춰 본다)
bash "$apps/scripts/lindera/fetch.sh"
export TTING_TASK_MANAGER_VERSION="$ver"
export TAURI_SIGNING_PRIVATE_KEY="$(cat "$key")"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
export APPLE_SIGNING_IDENTITY="-"
export GGML_NATIVE=OFF
unset APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD
(cd "$apps/src/apps/desktop" && pnpm tauri build --target aarch64-apple-darwin \
  --config src-tauri/tauri.bundle.conf.json --config src-tauri/tauri.renamed.conf.json5 \
  --config "{\"version\":\"$ver\"}" --bundles app,dmg)

b="$apps/target/aarch64-apple-darwin/release/bundle"
out="$apps/dist/release/$ver"
rm -rf "$out" && mkdir -p "$out"
cp "$b"/dmg/*.dmg "$out/"
cp "$b/macos/tting-task-manager.app.tar.gz" "$out/tting-task-manager_${ver}_aarch64.app.tar.gz"
cp "$b/macos/tting-task-manager.app.tar.gz.sig" "$out/tting-task-manager_${ver}_aarch64.app.tar.gz.sig"
app="$b/macos/tting-task-manager.app"
got="$("$app/Contents/MacOS/tting-task-manager" --version | awk '{print $2}')"
[ "$got" = "$ver" ] || { echo "CLI version $got != $ver" >&2; exit 1; }
old_cli="$app/Contents/MacOS/tting-os" # keep-legacy-name
[ "$("$old_cli" --version)" = "tting-task-manager $ver" ] || { echo "the old command name does not run the CLI" >&2; exit 1; }
[ ! -e "$app/Contents/Resources/pg" ] || { echo "bundle still has Resources/pg" >&2; exit 1; }
for d in lindera-ko-dic lindera-ipadic lindera-jieba; do
  [ -f "$app/Contents/Resources/lindera/$d/metadata.json" ] || { echo "bundle has no $d dictionary" >&2; exit 1; }
done
grep -q "mecab-ipadic" "$app/Contents/Resources/licenses/THIRD-PARTY-NOTICES.txt" \
  || { echo "bundle has no third-party notices" >&2; exit 1; }
codesign --verify --deep --strict "$app" || { echo "codesign verification failed" >&2; exit 1; }
codesign -dv "$app" 2>&1 | grep -E '^(Signature|Authority|TeamIdentifier)=' | head -3
for f in "$app"/Contents/MacOS/*; do
  sig="$(codesign -dvv "$f" 2>&1)"
  grep -q '^Signature=adhoc' <<<"$sig" || { echo "$f is not ad-hoc signed" >&2; exit 1; }
done
langs="$(jq -r '.required | join(",")' "$apps/locales/languages.json")"
got_langs="$(plutil -extract CFBundleLocalizations json -o - "$app/Contents/Info.plist" | jq -r 'join(",")')"
[ "$got_langs" = "$langs" ] || { echo "CFBundleLocalizations $got_langs != $langs" >&2; exit 1; }
for l in $(echo "$langs" | tr , ' '); do
  [ -f "$app/Contents/Resources/$l.lproj/InfoPlist.strings" ] || { echo "missing $l.lproj/InfoPlist.strings" >&2; exit 1; }
  grep -q '^NSMicrophoneUsageDescription = ' "$app/Contents/Resources/$l.lproj/InfoPlist.strings" \
    || { echo "$l.lproj/InfoPlist.strings has no microphone usage text" >&2; exit 1; }
done
# 이 둘이 없으면 macOS 가 마이크를 묻지도 않고 막는다 (보이스 모드)
plutil -extract NSMicrophoneUsageDescription raw "$app/Contents/Info.plist" >/dev/null \
  || { echo "Info.plist has no NSMicrophoneUsageDescription" >&2; exit 1; }
codesign -d --entitlements - --xml "$app" 2>/dev/null | grep -q "com.apple.security.device.audio-input" \
  || { echo "bundle has no microphone entitlement" >&2; exit 1; }

base="https://github.com/VMS-Holdings/tting-task-manager/releases/download/$tag"
upd="tting-task-manager_${ver}_aarch64.app.tar.gz"
jq -n --arg v "$ver" --arg now "$(date -u +%Y-%m-%dT%H:%M:%SZ)" --arg url "$base/$upd" --arg sig "$(cat "$out/$upd.sig")" \
  '{version: $v, notes: "tting-task-manager \($v)", pub_date: $now, platforms: {"darwin-aarch64": {signature: $sig, url: $url}}}' > "$out/latest.json"
(cd "$out" && for f in *.dmg *.app.tar.gz; do shasum -a 256 "$f" > "$f.sha256"; done)
ls -la "$out"

if [ "$dry" = 1 ]; then
  echo "dry-run: $out (not uploaded)"
  exit 0
fi
git tag "$tag" HEAD
git push -q origin "$tag"
gh release create "$tag" "$out"/* --title "tting-task-manager $ver" --latest \
  --notes "tting-task-manager $ver — macOS (Apple Silicon). Not notarized yet: on first launch macOS blocks it; open System Settings → Privacy & Security and click \"Open Anyway\"."
echo "released $tag"

# Windows · Linux 판은 GitHub Actions 가 빌드해 이 릴리스에 올리고 latest.json 에 합친다. 실패해도 맥 릴리스는 그대로 둔다.
if gh workflow run app-release.yml -R VMS-Holdings/tting-task-manager --ref main -f tag="$tag"; then
  echo "Windows · Linux build started: gh run list -R VMS-Holdings/tting-task-manager -w app-release.yml"
else
  echo "warning: could not start the Windows · Linux build. Run it later: gh workflow run app-release.yml -R VMS-Holdings/tting-task-manager -f tag=$tag" >&2
fi
