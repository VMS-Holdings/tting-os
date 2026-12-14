#!/usr/bin/env bash
# 내장 Postgres 사이드카 하나를 만든다 (sidecars.yml 이 플랫폼마다 부른다).
#   bash scripts/pg/build.sh <target triple> <out dir>
# theseus-rs/postgresql-binaries 의 공식 빌드를 받아(SHA-256 확인) pgvector 를 얹고, 앱에 필요한 것만 남겨 묶는다.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=versions.sh
source "$here/versions.sh"
triple="${1:?target triple}"
out="${2:?out dir}"
work="$(mktemp -d)"
name="postgresql-$PG_VERSION-$triple"
case "$triple" in
  *linux*)
    # Linux 는 소스에서 빌드한다 — 배포 빌드는 glibc 2.36 이상을 요구해 Ubuntu 22.04(glibc 2.35)에서 돌지 않는다.
    # 루프백 전용이라 ICU · readline · OpenSSL 없이 glibc · zlib 에만 기댄다. PostgreSQL 은 bin 기준 상대 경로로 lib · share 를 찾는다.
    src="postgresql-${PG_VERSION%.*}"
    curl -fsSL "https://ftp.postgresql.org/pub/source/v${PG_VERSION%.*}/$src.tar.bz2" -o "$work/src.tar.bz2"
    curl -fsSL "https://ftp.postgresql.org/pub/source/v${PG_VERSION%.*}/$src.tar.bz2.sha256" -o "$work/src.sha256"
    want="$(awk '{print $1}' "$work/src.sha256")"
    got="$(sha256sum "$work/src.tar.bz2" | awk '{print $1}')"
    [ "$want" = "$got" ] || { echo "PostgreSQL source SHA-256 mismatch" >&2; exit 1; }
    tar -xjf "$work/src.tar.bz2" -C "$work"
    (cd "$work/$src" && ./configure --prefix="$work/$name" --without-icu --without-readline --without-openssl \
       --with-zlib --disable-rpath >/dev/null && make -s -j"$(nproc)" >/dev/null && make -s install >/dev/null \
       && make -s -C contrib/pg_trgm install >/dev/null)
    ;;
  *)
    base="https://github.com/theseus-rs/postgresql-binaries/releases/download/$PG_VERSION"
    curl -fsSL "$base/$name.tar.gz" -o "$work/pg.tar.gz"
    curl -fsSL "$base/$name.tar.gz.sha256" -o "$work/pg.sha256"
    want="$(awk '{print $1}' "$work/pg.sha256")"
    if command -v sha256sum >/dev/null; then got="$(sha256sum "$work/pg.tar.gz" | awk '{print $1}')"; else got="$(shasum -a 256 "$work/pg.tar.gz" | awk '{print $1}')"; fi
    [ "$want" = "$got" ] || { echo "PostgreSQL archive SHA-256 mismatch" >&2; exit 1; }
    tar -xzf "$work/pg.tar.gz" -C "$work"
    ;;
esac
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
  *)
    make -C "$work/pgvector" PG_CONFIG="$pg/bin/pg_config" with_llvm=no OPTFLAGS=""
    make -C "$work/pgvector" PG_CONFIG="$pg/bin/pg_config" with_llvm=no install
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
       "$dst/lib/pgxs" "$dst/lib/pkgconfig" "$dst"/lib/*.a "$dst"/lib/*.lib \
       "$dst"/lib/libecpg* "$dst"/lib/libpgtypes* "$dst"/lib/postgresql/pgxs
# Linux: 바이너리가 묶음 안 lib 을 찾도록 $ORIGIN 기준 rpath 를 넣는다 (사용자 PC 에는 시스템 libpq 가 없다)
case "$triple" in
  *linux*)
    for f in "$dst"/bin/*; do patchelf --set-rpath '$ORIGIN/../lib' "$f"; done
    for f in "$dst"/lib/*.so*; do [ -L "$f" ] || patchelf --set-rpath '$ORIGIN' "$f"; done
    if [ -d "$dst/lib/postgresql" ]; then for f in "$dst"/lib/postgresql/*.so; do patchelf --set-rpath '$ORIGIN/..' "$f"; done; fi
    ;;
esac
for f in LICENSE COPYRIGHT; do [ -f "$pg/$f" ] && cp "$pg/$f" "$dst/POSTGRESQL-$f"; done
cp "$work/pgvector/LICENSE" "$dst/PGVECTOR-LICENSE"
printf '{"postgresql":"%s","pgvector":"%s","target":"%s"}\n' "$PG_VERSION" "$PGVECTOR_VERSION" "$triple" > "$dst/VERSION.json"

mkdir -p "$out"
asset="tting-os-pg-$PG_VERSION-$PGVECTOR_VERSION-$triple.tar.gz"
tar -C "$work/pg-out" -czf "$out/$asset" pg
echo "   $out/$asset ($(du -h "$out/$asset" | cut -f1))"
