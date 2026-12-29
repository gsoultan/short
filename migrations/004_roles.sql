-- What an account may do. Administrators, operators and viewers are the
-- server's team and share their links, domains and webhooks. A member, such
-- as anyone who signed up by themselves, has only their own.
ALTER TABLE users ADD COLUMN role TEXT NOT NULL DEFAULT 'member'
  CHECK (role IN ('administrator', 'operator', 'viewer', 'member'));
UPDATE users SET role = 'administrator' WHERE is_admin;
ALTER TABLE users DROP COLUMN is_admin;
CREATE INDEX users_team ON users(id) WHERE role <> 'member';

-- A removed account stays, since the team keeps its links.
ALTER TABLE users ADD COLUMN removed_at INTEGER;

-- The team's links, most clicked first.
CREATE INDEX links_clicks ON links(clicks, id);

-- What a key is for: `links`, `users` and `metrics`, with commas between.
ALTER TABLE api_keys ADD COLUMN permissions TEXT NOT NULL DEFAULT 'links';
