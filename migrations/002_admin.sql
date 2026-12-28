-- Who may change the server's own settings. Those are in `meta`.
ALTER TABLE users ADD COLUMN is_admin INTEGER NOT NULL DEFAULT 0;
