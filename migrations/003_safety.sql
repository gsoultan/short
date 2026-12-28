-- What the admin blocked, which its owner and the blocklists leave alone.
ALTER TABLE links ADD COLUMN is_removed INTEGER NOT NULL DEFAULT 0;
CREATE INDEX links_removed ON links(id) WHERE is_removed;
ALTER TABLE users ADD COLUMN suspended_at INTEGER;

-- One for each visitor who reported a link, known only by a keyed hash.
CREATE TABLE reports (
  link_id    INTEGER NOT NULL REFERENCES links(id) ON DELETE CASCADE,
  visitor    BLOB NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (link_id, visitor)
) STRICT, WITHOUT ROWID;

-- The admin's rules for where links may lead.
CREATE TABLE sites (
  host       TEXT PRIMARY KEY,
  is_allowed INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
