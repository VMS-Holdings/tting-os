#!/usr/bin/env bash
# 내장 Postgres 사이드카 하나를 만든다 (sidecars.yml 이 플랫폼마다 부른다, 설계서 07 §7 · 08 §3).
#   bash scripts/pg/build.sh <target triple> <out dir>
# theseus-rs/postgresql-binaries 의 공식 빌드를 받아(SHA-256 확인) pgvector 를 얹고, 앱에 필요한 것만 남겨 묶는다.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=versions.sh
source "$here/versions.sh"
triple="${1:?target triple}"
out="${2:?out dir}"
work="$(mktemp -d)"
# Linux 는 glibc 2.35(Ubuntu 22.04)에서도 돌도록 musl 빌드를 쓴다 (gnu 빌드는 glibc 2.36 이상을 요구한다).
src_triple="$triple"
case "$triple" in *linux-gnu) src_triple="${triple%-gnu}-musl" ;; esac
name="postgresql-$PG_VERSION-$src_triple"
base="https://github.com/theseus-rs/postgresql-binaries/releases/download/$PG_VERSION"

echo "== $name + pgvector $PGVECTOR_VERSION"
curl -fsSL "$base/$name.tar.gz" -o "$work/pg.tar.gz"
curl -fsSL "$base/$name.tar.gz.sha256" -o "$work/pg.sha256"
want="$(awk '{print $1}' "$work/pg.sha256")"
if command -v sha256sum >/dev/null; then got="$(sha256sum "$work/pg.tar.gz" | awk '{print $1}')"; else got="$(shasum -a 256 "$work/pg.tar.gz" | awk '{print $1}')"; fi
[ "$want" = "$got" ] || { echo "PostgreSQL 묶음 SHA-256 불일치" >&2; exit 1; }
tar -xzf "$work/pg.tar.gz" -C "$work"
pg="$work/$name"

git clone -q --depth 1 --branch "v$PGVECTOR_VERSION" https://github.com/pgvector/pgvector.git "$work/pgvector"
case "$triple" in
  *windows*)
    # MSVC 환경(vcvars)에서 부른다
    (cd "$work/pgvector" && PGROOT="$(cygpath -w "$pg")" nmake //NOLOGO //F Makefile.win && PGROOT="$(cygpath -w "$pg")" nmake //NOLOGO //F Makefile.win install)
    ;;
  *apple*)
    make -C "$work/pgvector" PG_CONFIG="$pg/bin/pg_config" PG_SYSROOT="$(xcrun --show-sdk-path)" with_llvm=no OPTFLAGS=""
    make -C "$work/pgvector" PG_CONFIG="$pg/bin/pg_config" PG_SYSROOT="$(xcrun --show-sdk-path)" with_llvm=no install
    ;;
  *linux*)
    # musl 로 빌드된 서버에 맞춰 Alpine(musl) 안에서 빌드한다
    docker run --rm -v "$work:/w" -w /w alpine:3.20 sh -c \
      "apk add --no-cache build-base clang >/dev/null && make -C pgvector PG_CONFIG=/w/$name/bin/pg_config with_llvm=no OPTFLAGS='' && make -C pgvector PG_CONFIG=/w/$name/bin/pg_config with_llvm=no install"
    sudo chown -R "$(id -u):$(id -g)" "$work"
    ;;
esac

# 필요한 것만 남긴다: 서버 · initdb · pg_ctl · 백업/업그레이드 · psql, lib · share. JIT(LLVM) · Python · 헤더는 뺀다.
dst="$work/pg-out/pg"
mkdir -p "$dst/bin"
ext=""; case "$triple" in *windows*) ext=".exe" ;; esac
for b in postgres initdb pg_ctl pg_dump pg_restore pg_upgrade pg_isready psql; do
  cp "$pg/bin/$b$ext" "$dst/bin/"
done
# Windows 는 DLL 이 bin 에 있다
case "$triple" in *windows*) cp "$pg"/bin/*.dll "$dst/bin/" ;; esac
cp -R "$pg/lib" "$pg/share" "$dst/"
rm -rf "$dst"/lib/libLLVM* "$dst"/lib/llvmjit* "$dst/lib/bitcode" "$dst"/lib/python* "$dst/lib/Python" "$dst"/lib/plpython* \
       "$dst/lib/pgxs" "$dst/lib/pkgconfig" "$dst"/lib/*.a "$dst"/lib/*.lib
for f in LICENSE COPYRIGHT; do [ -f "$pg/$f" ] && cp "$pg/$f" "$dst/POSTGRESQL-$f"; done
cp "$work/pgvector/LICENSE" "$dst/PGVECTOR-LICENSE"
printf '{"postgresql":"%s","pgvector":"%s","target":"%s"}\n' "$PG_VERSION" "$PGVECTOR_VERSION" "$triple" > "$dst/VERSION.json"

mkdir -p "$out"
asset="tting-os-pg-$PG_VERSION-$PGVECTOR_VERSION-$triple.tar.gz"
tar -C "$work/pg-out" -czf "$out/$asset" pg
echo "   $out/$asset ($(du -h "$out/$asset" | cut -f1))"
