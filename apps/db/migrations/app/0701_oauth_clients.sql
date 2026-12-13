-- accounts (05 §1): OAuth 클라이언트 캐시. 공개 클라이언트 ID 만 두고, 시크릿 · 토큰 열은 두지 않는다.
CREATE TABLE oauth_clients (
  id           text PRIMARY KEY,
  provider     text NOT NULL,
  method       text NOT NULL CHECK (method IN ('dcr', 'my_app')),
  issuer       text NOT NULL DEFAULT '',
  redirect_uri text NOT NULL DEFAULT '',
  client_id    text NOT NULL,
  created_at   timestamptz NOT NULL DEFAULT now(),
  UNIQUE (method, provider, issuer, redirect_uri)
);
CREATE INDEX oauth_clients_issuer ON oauth_clients (issuer, redirect_uri) WHERE method = 'dcr';
