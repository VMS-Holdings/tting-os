# 내장 Postgres 사이드카 버전 (바꾸면 sidecars.yml 이 새 릴리스를 만들고 sidecars.lock 을 고친다)
PG_VERSION=17.12.0
PGVECTOR_VERSION=0.8.1
SIDECAR_TAG="sidecars-v$PG_VERSION-$PGVECTOR_VERSION"
