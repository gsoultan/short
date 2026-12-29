# short

A URL shortener you run yourself: one program, one folder of data.

- Short links with your own endings, end dates and passwords.
- Rules that send people elsewhere by country or device, and A/B splits
  that keep each visitor on the same side.
- Clicks, visitors, referrers, countries, devices and browsers, without
  third-party trackers. No visitor addresses are stored.
- Links checked for phishing when they are made and again later, a page that
  shows where a link leads (add `+` to it), reports from visitors, and
  tools for the admin to block links, sites and accounts.
- A live page for the admin with the processor, memory, disk and visits of
  the server.
- Users with roles, who share one set of links.
- Your own domains, CSV import and export, QR codes, webhooks, API keys, and
  a REST, gRPC and Connect API.
- An app that installs on phones and computers and works offline.

The server is Rust on [beerus](https://github.com/gsoultan/beerus), with
SQLite for links and accounts and
[TalusDB](https://github.com/gsoultan/talusdb) for clicks. The app is React
19, Mantine and Tailwind, and is built into the program.

## Run it

### On Linux

Take the package for your system from the
[releases](https://github.com/gsoultan/short/releases):

```sh
sudo apt install ./short_1.2.3_amd64.deb          # Debian 10, Ubuntu 20.04 or later
sudo dnf install ./short-1.2.3-1.x86_64.rpm       # RHEL 8 or later, Fedora
```

There are packages for ARM as well (`arm64`, `aarch64`). Either one starts
`short` as a systemd service, which also starts with the machine and comes
back after a crash. It listens on `127.0.0.1:8080`, for a
[proxy](#behind-a-proxy) on the same machine, which it already trusts. Set at least
`BASE_URL` in `/etc/short/short.env`, then restart it:

```sh
sudo systemctl restart short
systemctl status short
journalctl -u short -f        # its log
```

The data is in `/var/lib/short`. [Updates](#updates) keep it and the
configuration, and removing the package leaves the data.

### With Docker

```sh
docker build -t short .
docker run -d --name short -p 127.0.0.1:8080:8080 -v short:/data \
  -e BASE_URL=https://sho.rt -e TRUST_PROXY=1 short
```

This is for a [proxy](#behind-a-proxy) on the same machine. With
`TRUST_PROXY=1`, nobody else may reach the port: they could claim any address,
and so get around the limits on sign-ins and passwords. To try it without a
proxy, leave `TRUST_PROXY` out and use `BASE_URL=http://localhost:8080`.

### From source

With [Rust](https://rustup.rs) and
[Bun](https://bun.sh) 1.5:

```sh
(cd web && bun install && bun run build)
cargo build --release
BASE_URL=http://localhost:8080 target/release/short
```

### Then

A new server writes a link to its log, such as
`https://sho.rt/setup#K7QF-9XWM-2HTR`. Open it to make the admin account, check
where the data is, and choose who else may use the server. Until then nobody can
make an account. The code is new at each start, and `/setup` closes once there
is an account.

```sh
journalctl -u short | grep setup     # or: docker logs short 2>&1 | grep setup
```

The admin can change those choices under Settings, and add people under Users.

A server that had accounts before it had admins stays as it was. To name an
admin there, or another one on any server:

```sh
short admin you@example.com          # or: docker exec short short admin you@example.com
sudo -u short env DATA_DIR=/var/lib/short short admin you@example.com    # with a package
```

### Users

An administrator adds people under Users with a role:

| Role | |
| --- | --- |
| Administrator | Everything: links, domains, webhooks, users, settings and safety |
| Operator | Creates, changes and deletes the team's links, also on its domains |
| Viewer | Sees the team's links and their clicks, and changes nothing |
| Member | Has links, domains and webhooks of their own, which only they see |

The first three are the team, and share one set of links, domains and
webhooks. Whoever makes an account by themselves is a member. Making a member
an operator, say, brings their links into the team.

The server sends no email, so it shows a new user's password once, to pass
on. An administrator gives out a new one the same way when someone forgets
theirs. If the only administrator does, name another with `short admin`.

Someone who is removed can't sign in, and their API keys stop. The team keeps
their links. This can be undone for a day.

## Updates

The server looks for a new release on GitHub once a day. The admin sees it
under Settings, and can also look for one there at any time.

With the deb or rpm package, *Update now* installs it, and *Update
automatically* installs every new release by itself. That one is off until you
turn it on. The server is away for a few seconds while it starts again. From a
terminal:

```sh
short update --check
sudo short update
journalctl -u short-update      # what the updater did, when the server asked
```

- The server runs as a user that cannot change its own program. It can only
  ask `short-update.service`, which runs as root, and which finds the newest
  release for itself.
- A package is installed only when its
  [attestation](https://docs.github.com/en/actions/concepts/security/artifact-attestations)
  proves that the release workflow of this repository built it from the tag of
  that version. Prereleases and older versions are never installed.
- Every update backs up the database first, also one you install by hand; see
  [below](#backups-before-updates).
- `apt-mark hold short` keeps the updater from changing the package.
  `UPDATE_URL=0` in `/etc/short/short.env` stops the server from looking.
- A version that is years old may not know the keys that prove new releases. It
  says so, and the new package then has to be installed by hand, once.

Versions up to 1.1.0 have no updater: install the next package by hand. In
Docker, the server only says that there is a new release, and only when it knows
its own version. Nothing backs up by itself there, so do that first. Then build
the new one, and start it with the same volume:

```sh
docker exec short short backup /data/backup-1
git fetch --tags && git checkout v1.2.3
docker build -t short --build-arg SHORT_VERSION=1.2.3 .
```

### Backups before updates

The deb and rpm packages copy the database before they change anything, however
they are installed: from Settings, automatically, with `short update`, or with
`dpkg`, `apt` or `rpm`. The copy is in `/var/lib/short/backups`, named after the
time and the version it is from. The newest five are kept.

When the copy fails, as on a full disk, nothing is installed and the server
keeps running. `sudo SHORT_NO_BACKUP=1 dpkg -i …` installs without one.

Click history is left out while the server runs. An update does not touch it,
and the totals of each link are in the copy.

A new version can change the database in a way the one before does not know. To
go back, put the copy in place before you install the old package. Links and
accounts made since the update are lost:

```sh
sudo systemctl stop short
cd /var/lib/short
sudo rm -f short.db-wal short.db-shm
sudo cp backups/update-20261229-104500-from-1.1.0/short.db short.db
sudo dpkg -i short_1.1.0_amd64.deb      # or: sudo rpm -U --oldpackage short-1.1.0-1.x86_64.rpm
sudo systemctl start short
```

## Configuration

| Variable | Default | |
| --- | --- | --- |
| `BASE_URL` | `http://localhost:8080` | Where people reach the server. Its host is the main short domain. |
| `LISTEN` | `0.0.0.0:8080` | Address and port to listen on. |
| `DATA_DIR` | `data` (`/data` in the image, `/var/lib/short` in the packages) | The folder with everything. |
| `WORKERS` | all cores | Threads that serve requests. |
| `TRUST_PROXY` | `0` | Which [proxies](#behind-a-proxy) to believe about a visitor's address: `1`, or a list like `127.0.0.1,cloudflare`. |
| `ALLOW_SIGN_UP` | the admin's choice | `1` or `0`: whether anyone may make an account. The admin cannot change it then. Accounts made before keep working. |
| `GEOIP_DB` | | A country database in MaxMind's format, such as [GeoLite2 Country](https://dev.maxmind.com/geoip/geolite2-free-geolocation-data) or [DB-IP Lite](https://db-ip.com/db/download/ip-to-country-lite). Without one, countries are unknown and rules with a country never fit. |
| `BLOCKLIST_URL` | [PhishDestroy's list](https://github.com/phishdestroy/destroylist) | Lists of bad sites on the web, with commas between. They are read at the start and every hour. `0` for none. |
| `BLOCKLIST_FILE` | | Sites no link may lead to, one host or address a line. Read again when it changes. |
| `SAFE_BROWSING_KEY` | | A [Google Safe Browsing](https://developers.google.com/safe-browsing) key. Links are checked when they are made and once a day. The addresses links lead to are sent to Google. |
| `UPDATE_URL` | GitHub | Where to look for [new releases](#updates). `0` to never look. |
| `DNS_SERVER` | the system's | Where to look up the records of domains, like `1.1.1.1:53`. |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | | Where to send metrics and traces, with OTLP over HTTP. |
| `ALLOW_PRIVATE_WEBHOOKS` | `0` | `1` lets webhooks reach private addresses. For development. |

### Behind a proxy

Put a proxy in front for HTTPS, and set `BASE_URL` to the `https://` address
people use. The proxy must pass on:

- `Host`, which says whose link it is. A name that is neither the main domain
  nor a verified one has no links.
- `X-Forwarded-For`, with the visitor's address at the end. `TRUST_PROXY` says
  whether to believe it. Limits on sign-ins and passwords, countries and
  visitor counts all depend on it: without it, everyone shares the proxy's
  address, and one visitor's wrong passwords lock out all. The server says so
  in its log when it sees the header and may not use it.

| In front | `TRUST_PROXY` |
| --- | --- |
| One proxy or tunnel, and nothing else can reach the port | `1` |
| The same, but others can reach the port | the proxy's address, like `127.0.0.1` |
| Several proxies in a row | all their addresses or networks, like `127.0.0.1,10.0.0.0/24` |
| Cloudflare, then a proxy on this machine | `127.0.0.1,cloudflare` |
| Cloudflare, straight to this server | `cloudflare` |

List only proxies: whoever is on the list can claim any address. `cloudflare`
stands for [Cloudflare's networks](https://www.cloudflare.com/ips/), and
takes the visitor from `CF-Connecting-IP`. Without a tunnel, also let only
your own Cloudflare zone reach the server, with [Authenticated Origin
Pulls](https://developers.cloudflare.com/ssl/origin-configuration/authenticated-origin-pull/)
on the proxy: other Cloudflare customers use the same networks.

#### Cloudflare Tunnel

No open port, and no certificate to look after. Make a tunnel in
Cloudflare's dashboard, give it the hostname `sho.rt` with the service
`http://short:8080`, and run this with its token in `TUNNEL_TOKEN`:

```yaml
services:
  short:
    build: .
    restart: unless-stopped
    environment:
      BASE_URL: https://sho.rt
      TRUST_PROXY: "1" # only the tunnel can reach the port
    volumes: [short:/data]
  tunnel:
    image: cloudflare/cloudflared:latest
    restart: unless-stopped
    command: tunnel --no-autoupdate run
    environment:
      TUNNEL_TOKEN: ${TUNNEL_TOKEN}
volumes:
  short:
```

Without Docker, the service is `http://localhost:8080`; set
`LISTEN=127.0.0.1:8080` and `TRUST_PROXY=1`.

- Leave the tunnel's *HTTP Host Header* setting empty.
- For another domain, add it as a hostname of the same tunnel. It has to be in
  the same Cloudflare account. The app still wants its TXT record, but not
  its CNAME: the tunnel makes its own.
- Make no cache rule that caches everything: visits answered by Cloudflare are
  not counted.
- gRPC [does not work](https://developers.cloudflare.com/cloudflare-one/faq/cloudflare-tunnels-faq/)
  through a tunnel's public hostname. The app, REST and Connect do.

#### nginx

```nginx
location / {
	proxy_pass http://127.0.0.1:8080;
	proxy_set_header Host $http_host;
	proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
	client_max_body_size 2m; # for large imports
}
```

#### Caddy

[Caddy](https://caddyserver.com) sends both headers by itself, and gets a
certificate for each domain people connect in the app:

```
{
	on_demand_tls {
		ask http://localhost:8080/api/tls-allowed
	}
}

https:// {
	tls {
		on_demand
	}
	reverse_proxy localhost:8080
}
```

## Security

- Passwords are hashed with Argon2id; sessions and API keys are stored only
  as hashes. Changing a password under Settings ends every other session.
- Wrong passwords are limited for each address, and for each account from
  everywhere together. Someone guessing cannot lock you out where you signed
  in before.
- The data folder is made readable only by the user the server runs as. It
  holds the signing keys, so keep one you made yourself just as closed.
- Webhooks never reach private addresses, unless `ALLOW_PRIVATE_WEBHOOKS`
  is on.

### Phishing

People who phish like short links, since they hide where they lead.

- Every address of a link is checked when it is made or changed, those for
  some countries, devices or sides of a split too, and all links are checked
  again when a list changes. A link that turns out bad stops opening.
- The lists are downloaded, so no address leaves the server. Only
  `SAFE_BROWSING_KEY` sends them, to Google. No list knows a site that went up
  minutes ago, so set it on a public server.
- Links to other shorteners, such as `bit.ly`, are refused, since they hide
  the same thing. The admin can allow one.
- Anyone can add `+` to a short link, like `https://sho.rt/launch+`, to see
  where it leads without going there, and report it.
- The admin sees reports under Safety, and can block a link, everything on a
  site, or an account with all its links. A site that a list has by mistake
  can be allowed there.
- Only people with an account can shorten links. Under Settings, the admin
  chooses whether anyone may make one.

## Metrics

The admin sees what the server uses under Metrics: processor, memory, visits a
second, and the size of the disk and the data. The server looks once a second,
which takes some microseconds and no new memory, and remembers the last five
minutes in memory. None of it is stored, and it starts again when the server
does. Outside Linux, most of the numbers are missing.

The page asks for what is new every second while someone looks at it. To keep
metrics for longer, send them elsewhere with `OTEL_EXPORTER_OTLP_ENDPOINT`: that
has visits by outcome, clicks that were lost, and the times of API calls, but not
the processor and memory.

## Back up and restore

```sh
short backup /backups/2026-12-28        # or: docker exec short short backup /data/backup-1

# With a package, as the user the service runs as:
sudo -u short env DATA_DIR=/var/lib/short short backup /var/lib/short/backup-1
```

This copies links, accounts and totals while the server runs. Click history
is copied only while the server is stopped. The folder must not exist yet.
To restore, start the server with `DATA_DIR` set to the copy.

The copy holds the key that signs domain records, and webhook secrets. Keep
it as safe as the data itself.

## API

Make a key under API keys in the app. `/api/openapi.json` describes every
call.

```sh
curl https://sho.rt/api/v1/links \
  -H "Authorization: Bearer sk_…" -H "Content-Type: application/json" \
  -d '{"url": "https://example.com/a/long/address", "alias": "launch"}'
```

| | |
| --- | --- |
| `POST /api/v1/links` | Make a link |
| `GET /api/v1/links?query=&status=&sort=&cursor=&limit=` | List links |
| `GET`, `PATCH`, `DELETE /api/v1/links/{id}` | Read, change or delete one |
| `GET /api/v1/links/{id}/stats?days=30` | Read its clicks |
| `POST /api/v1/links/import` | Make up to 200 links |
| `GET /api/v1/qr?code=launch` | Draw a QR code |

An administrator can also make a key that manages users:

| | |
| --- | --- |
| `GET /api/v1/users?query=&cursor=&limit=` | List users |
| `POST /api/v1/users` | Add one, with `email` and `role`; answers with their password |
| `PATCH`, `DELETE /api/v1/users/{id}` | Change their role, or remove them |
| `POST /api/v1/users/{id}/restore` | Bring back one removed less than a day ago |
| `POST /api/v1/users/{id}/password` | Give them a new password |

Or one that reads the server's metrics:

| | |
| --- | --- |
| `GET /api/v1/metrics?after=` | Read the last five minutes, or only what came after the `at` of a sample |

A key does what was chosen when it was made, and never more than its owner
may. None can add or change administrators. Keys, domains, webhooks and
settings are changed in the app. To repeat a request that got no answer, send the same `request_id`
both times, and only one link is made.

The same calls work over gRPC and Connect, from
[`api/short.proto`](api/short.proto).

## Webhooks

A webhook gets a `POST` when a link reaches 100, 1,000, 10,000 or 100,000
clicks:

```json
{
  "id": 7,
  "event": "link.milestone",
  "created_at": 1798434000,
  "link": { "id": 3, "code": "launch", "short_url": "https://sho.rt/launch" },
  "clicks": 1000
}
```

A test has the event `test`. Any 2xx answer within ten seconds counts as
delivered. Anything else is tried 8 times over about two days, so the same
`id` can arrive twice.

`X-Short-Signature: t=1798434000,v1=5257a8…` proves where it came from. `v1`
is the hex HMAC-SHA256 of `t`, a dot and the raw body, keyed with the
signing secret. Compare it in constant time, and refuse an old `t`.

## Develop

```sh
cargo run                          # the server, on :8080
cd web && bun install && bun run dev    # the app, on :5173, using that server

cargo test                         # the server, end to end
bun run test && bun run e2e        # the app; e2e needs a built app and server
```

After changing the API's Rust types, run `kakarot proto .` and then
`bun run proto` in `web/`.

### Release

The version is the Git tag. Nothing in the code has to change:

```sh
git tag v1.2.3 && git push origin v1.2.3
```

[GoReleaser](https://goreleaser.com) then builds the packages and puts them
in a GitHub release, once all checks pass. A tag like `v1.3.0-rc.1` makes a
prerelease. To build the packages without releasing them, with
[Zig](https://ziglang.org) and
[cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild), build the web
app and run `goreleaser release --snapshot --clean`.

### Measure

To measure redirects, make some links and run
`cargo run --release --example load -- localhost:8080 code1,code2`. On a
4-core virtual machine that also ran the test itself, with every click
stored:

| Connections | Redirects a second | p50 | p99 | p99.9 |
| --- | --- | --- | --- | --- |
| 1 | 28,000 | 0.03 ms | 0.06 ms | 0.09 ms |
| 16 | 128,000 | 0.10 ms | 0.42 ms | 2.8 ms |
| 64 | 149,000 | 0.37 ms | 1.3 ms | 4.6 ms |

## Licence

[MIT](LICENSE)
