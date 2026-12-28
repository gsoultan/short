CREATE TABLE meta (
  key   TEXT PRIMARY KEY,
  value BLOB NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE users (
  id             INTEGER PRIMARY KEY,
  email          TEXT NOT NULL COLLATE NOCASE UNIQUE,
  password_hash  TEXT NOT NULL,
  retention_days INTEGER NOT NULL DEFAULT 365,
  created_at     INTEGER NOT NULL
) STRICT;

CREATE TABLE sessions (
  token_hash BLOB PRIMARY KEY,
  user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
CREATE INDEX sessions_user ON sessions(user_id);
CREATE INDEX sessions_expiry ON sessions(expires_at);

CREATE TABLE api_keys (
  id           INTEGER PRIMARY KEY,
  user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name         TEXT NOT NULL,
  prefix       TEXT NOT NULL,
  key_hash     BLOB NOT NULL UNIQUE,
  last_used_at INTEGER NOT NULL DEFAULT 0,
  created_at   INTEGER NOT NULL,
  revoked_at   INTEGER
) STRICT;
CREATE INDEX api_keys_user ON api_keys(user_id);

-- Domain 1 is the server's own. An unverified claim must not keep the
-- owner of a domain out, so only verified hosts are unique.
CREATE TABLE domains (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  user_id     INTEGER REFERENCES users(id) ON DELETE CASCADE,
  host        TEXT NOT NULL COLLATE NOCASE,
  token       TEXT NOT NULL,
  verified_at INTEGER,
  checked_at  INTEGER NOT NULL DEFAULT 0,
  problem     TEXT NOT NULL DEFAULT '',
  UNIQUE (user_id, host)
) STRICT;
CREATE UNIQUE INDEX domains_verified ON domains(host) WHERE verified_at IS NOT NULL;

CREATE TABLE links (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  domain_id     INTEGER NOT NULL REFERENCES domains(id),
  code          TEXT NOT NULL,
  target_url    TEXT NOT NULL,
  weight        INTEGER NOT NULL DEFAULT 1,
  user_id       INTEGER REFERENCES users(id) ON DELETE CASCADE,
  clicks        INTEGER NOT NULL DEFAULT 0,
  expires_at    INTEGER,
  password_hash TEXT,
  is_blocked    INTEGER NOT NULL DEFAULT 0,
  created_at    INTEGER NOT NULL,
  deleted_at    INTEGER,
  request_id    TEXT,
  UNIQUE (domain_id, code)
) STRICT;
CREATE UNIQUE INDEX links_request ON links(user_id, request_id) WHERE request_id IS NOT NULL;
CREATE INDEX links_user ON links(user_id, id);
CREATE INDEX links_user_clicks ON links(user_id, clicks, id);
CREATE INDEX links_deleted ON links(deleted_at) WHERE deleted_at IS NOT NULL;

-- Country and device rules, and the other sides of an A/B split.
-- AUTOINCREMENT, because click events keep pointing at removed targets.
CREATE TABLE link_targets (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  link_id    INTEGER NOT NULL REFERENCES links(id) ON DELETE CASCADE,
  position   INTEGER NOT NULL,
  target_url TEXT NOT NULL,
  country    TEXT NOT NULL DEFAULT '',
  device     TEXT NOT NULL DEFAULT '',
  weight     INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE INDEX link_targets_link ON link_targets(link_id, position);

CREATE TABLE webhooks (
  id         INTEGER PRIMARY KEY,
  user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  url        TEXT NOT NULL,
  secret     TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  deleted_at INTEGER
) STRICT;
CREATE INDEX webhooks_user ON webhooks(user_id);

CREATE TABLE milestones (
  id         INTEGER PRIMARY KEY,
  link_id    INTEGER NOT NULL REFERENCES links(id) ON DELETE CASCADE,
  clicks     INTEGER NOT NULL,
  reached_at INTEGER NOT NULL,
  UNIQUE (link_id, clicks)
) STRICT;

-- A test delivery has no milestone. One without next_at is finished:
-- delivered, or failed for good.
CREATE TABLE webhook_deliveries (
  id              INTEGER PRIMARY KEY,
  webhook_id      INTEGER NOT NULL REFERENCES webhooks(id) ON DELETE CASCADE,
  milestone_id    INTEGER REFERENCES milestones(id) ON DELETE CASCADE,
  attempts        INTEGER NOT NULL DEFAULT 0,
  response_status INTEGER NOT NULL DEFAULT 0,
  error           TEXT NOT NULL DEFAULT '',
  created_at      INTEGER NOT NULL,
  next_at         INTEGER,
  delivered_at    INTEGER
) STRICT;
CREATE INDEX webhook_deliveries_hook ON webhook_deliveries(webhook_id, id);
CREATE INDEX webhook_deliveries_milestone ON webhook_deliveries(milestone_id);
CREATE INDEX webhook_deliveries_due ON webhook_deliveries(next_at) WHERE next_at IS NOT NULL;
