CREATE TABLE users (id TEXT PRIMARY KEY, email TEXT UNIQUE, name TEXT NOT NULL DEFAULT '',
  created INTEGER NOT NULL, deleted INTEGER);
CREATE TABLE codes (email TEXT PRIMARY KEY, hash TEXT NOT NULL, expires INTEGER NOT NULL,
  tries INTEGER NOT NULL DEFAULT 0, hour INTEGER NOT NULL, sent_in_hour INTEGER NOT NULL);
CREATE TABLE sessions (id TEXT PRIMARY KEY, user TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  token_hash TEXT NOT NULL UNIQUE, prev_hash TEXT, prev_until INTEGER, strength TEXT NOT NULL,
  passkey TEXT, device TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL, seen INTEGER NOT NULL,
  rotated INTEGER NOT NULL, expires INTEGER NOT NULL);
CREATE INDEX sessions_user ON sessions(user);
CREATE INDEX sessions_prev ON sessions(prev_hash);
CREATE TABLE challenges (id TEXT PRIMARY KEY, bytes TEXT NOT NULL, expires INTEGER NOT NULL);
CREATE TABLE passkeys (id TEXT PRIMARY KEY, user TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  company TEXT, credential_id TEXT NOT NULL, public_key TEXT NOT NULL, label TEXT NOT NULL,
  state TEXT NOT NULL, rule_id INTEGER, created INTEGER NOT NULL, used INTEGER,
  UNIQUE (credential_id, user));
CREATE INDEX passkeys_credential ON passkeys(credential_id);
