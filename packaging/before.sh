#!/bin/sh
# Before the files are installed, for the deb and the rpm: make the user the
# service runs as, and back up the database that a new version may change.
#
# This runs for every update, by hand or by the server, and is the new
# package's own. So it also covers the update from a version that had none.
set -e
# Another version could not be installed, and dpkg goes back to this one.
if [ "$1" = abort-upgrade ]; then exit 0; fi

getent group short >/dev/null || groupadd --system short
getent passwd short >/dev/null || useradd --system --gid short \
    --home-dir /var/lib/short --no-create-home --shell /usr/sbin/nologin short

# Where the data is: what the running server was told, or else what it would
# be told when it starts.
last() { sed -n "s/^DATA_DIR=//p" | tail -n 1 | tr -d "\"'"; }
data=
if [ -d /run/systemd/system ]; then
    pid=$(systemctl show -p MainPID short.service | sed 's/^MainPID=//') || pid=0
    if [ "${pid:-0}" -gt 0 ]; then
        data=$(tr '\0' '\n' <"/proc/$pid/environ" | last) || data=
    fi
fi
if [ -z "$data" ] && [ -r /etc/short/short.env ]; then data=$(last </etc/short/short.env); fi
if [ -z "$data" ] && [ -d /run/systemd/system ]; then
    data=$(systemctl show -p Environment short.service | sed 's/^Environment=//' | tr ' ' '\n' | last) || data=
fi
data=${data:-/var/lib/short}

if [ ! -f "$data/short.db" ]; then
    if [ -x /usr/bin/short ]; then echo "short: there is no database in $data to back up"; fi
    exit 0
fi
if [ "${SHORT_NO_BACKUP:-}" = 1 ]; then
    echo "short: not backing up, since SHORT_NO_BACKUP is 1"
    exit 0
fi

# All as the server's user: the folder is theirs, and root should not follow
# what they put there.
as_short() { setpriv --reuid short --regid short --clear-groups "$@"; }
umask 077
version=
if [ -x /usr/bin/short ]; then version=$(/usr/bin/short --version | sed 's/^short //') || version=; fi
to="$data/backups/update-$(date +%Y%m%d-%H%M%S)-from-${version:-unknown}"
back_up() {
    as_short mkdir -p "$data/backups" || return 1
    if [ -x /usr/bin/short ]; then
        as_short env DATA_DIR="$data" /usr/bin/short backup "$to"
        return
    fi
    # The package was removed and its data stayed, so no server uses it.
    as_short mkdir "$to" && as_short cp "$data/short.db" "$to/" || return 1
    if [ -f "$data/short.db-wal" ]; then as_short cp "$data/short.db-wal" "$to/"; fi
}
if ! back_up; then
    as_short rm -rf "$to" || true
    echo "short: the database in $data could not be backed up, so nothing was updated." >&2
    echo "short: to update without a backup, set SHORT_NO_BACKUP=1" >&2
    exit 1
fi
if [ ! -x /usr/bin/short ]; then echo "Copied the database to $to."; fi

# Keep the newest five, and everything that has another name.
as_short find "$data/backups" -mindepth 1 -maxdepth 1 -type d -name 'update-*-from-*' |
    sort -r | tail -n +6 | while IFS= read -r old; do as_short rm -rf "$old" || true; done
