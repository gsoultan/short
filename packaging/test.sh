#!/bin/bash
# Installs a package and checks it. It changes the machine it runs on, so
# run it as root in a container, or on one that is thrown away:
#
#   docker run --rm -v "$PWD:/short:ro" debian:12 /short/packaging/test.sh /short/dist/short_1.2.3_amd64.deb
#   docker run --rm -v "$PWD:/short:ro" almalinux:9 /short/packaging/test.sh /short/dist/short-1.2.3-1.x86_64.rpm
#
# Where systemd runs, it checks the service too: that it starts, comes back
# after a crash, and restarts when the package is installed over itself.
set -euo pipefail

package=$1
case $package in
*.deb) install='dpkg -i' reinstall='dpkg -i' remove='dpkg -r' ;;
*.rpm) install='rpm -U' reinstall='rpm -U --replacepkgs' remove='rpm -e' ;;
*) echo "not a deb or an rpm: $package" >&2 && exit 2 ;;
esac

fail() {
    echo "FAILED: $*" >&2
    if [[ -d /run/systemd/system ]]; then journalctl -u short --no-pager -n 30 >&2; fi
    exit 1
}
healthy() {
    for _ in $(seq 100); do
        # Not every image has curl.
        if (
            exec 3<>/dev/tcp/127.0.0.1/8080
            printf 'GET /healthz HTTP/1.1\r\nHost: localhost:8080\r\nConnection: close\r\n\r\n' >&3
            head -1 <&3 | grep -q ' 200'
        ) 2>/dev/null; then return; fi
        sleep 0.1
    done
    fail "$1: the server does not answer"
}
pid() { systemctl show -P MainPID short; }

$install "$package"
short --version
[[ $(stat -c '%a %U' /etc/short/short.env) == '600 root' ]] || fail "others can read the configuration"
[[ -e /etc/systemd/system/multi-user.target.wants/short.service ]] || fail "it does not start at boot"
echo "ok: installed, and starts at boot"

echo '# mine' >>/etc/short/short.env
if [[ -d /run/systemd/system ]]; then
    healthy "after the install"
    [[ $(stat -c %U "/proc/$(pid)") == short ]] || fail "it does not run as short"
    echo "ok: the service runs"

    # It has nothing newer to install, or GitHub does not answer. Either
    # way the updater says so, where the server can read it.
    systemctl is-active -q short-update.path || fail "nothing waits for the server to ask for an update"
    as_short() { setpriv --reuid short --regid short --clear-groups "$@"; }
    as_short touch /run/short/update
    for _ in $(seq 300); do
        if [[ -s /run/short-update/problem ]]; then break; fi
        sleep 0.1
    done
    as_short cat /run/short-update/problem || fail "the updater did not run"
    [[ ! -e /run/short/update ]] || fail "the request is still there"
    if as_short touch /run/short-update/problem 2>/dev/null; then fail "the server can write for the updater"; fi
    echo "ok: the server can ask for an update"

    old=$(pid)
    kill -9 "$old"
    sleep 3
    healthy "after a crash"
    [[ $(pid) != "$old" ]] || fail "it was not started again"
    echo "ok: started again after a crash"

    old=$(pid)
    $reinstall "$package"
    healthy "after the second install"
    [[ $package == *.rpm || $(pid) != "$old" ]] || fail "it was not restarted"
else
    $reinstall "$package"
    install -d -o short -g short -m 750 /var/lib/short
    # As the service would: with the configuration that the package has.
    set -a && . /etc/short/short.env && set +a
    DATA_DIR=/var/lib/short setpriv --reuid short --regid short --clear-groups short &
    healthy "started by hand"
fi
grep -q '# mine' /etc/short/short.env || fail "the second install lost the configuration"
echo "ok: installed again, with the same configuration"

setpriv --reuid short --regid short --clear-groups env DATA_DIR=/var/lib/short \
    short backup /var/lib/short/backup-1
[[ -f /var/lib/short/backup-1/short.db ]] || fail "the backup is missing"
echo "ok: backed up"

# Every installation over another backs up first, and five are kept.
backups=/var/lib/short/backups
count() { find $backups -name 'update-*-from-*' | wc -l; }
mkdir -p $backups/mine && chown -R short: $backups
for _ in $(seq 6); do
    $reinstall "$package" >/dev/null
    # systemd gives up on a service that starts five times in ten seconds.
    sleep 3
done
[[ $(count) == 5 ]] || fail "there are $(count) backups from before updates"
[[ -d $backups/mine ]] || fail "a backup that someone made is gone"
newest=$(find $backups -name 'update-*-from-*' | sort | tail -1)
[[ $(stat -c '%a %U' "$newest") == '700 short' ]] || fail "others can read the backup"
[[ $(head -c 15 "$newest/short.db") == 'SQLite format 3' ]] || fail "the backup is no database"
[[ $newest == *-from-$(short --version | cut -d' ' -f2) ]] || fail "$newest does not say what it is from"
echo "ok: an update backs up the database first"

# Without a backup there is no update.
mv $backups $backups.away
touch $backups
if $reinstall "$package"; then fail "it was updated without a backup"; fi
healthy "after an update that was refused"
SHORT_NO_BACKUP=1 $reinstall "$package"
healthy "after an update without a backup"
rm $backups
mv $backups.away $backups
echo "ok: no backup, no update"

$remove short
if [[ -d /run/systemd/system ]] && systemctl is-active -q short; then fail "it still runs"; fi
if [[ -d /run/systemd/system ]] && systemctl is-active -q short-update.path; then fail "the updater still waits"; fi
[[ ! -e /usr/bin/short ]] || fail "the program is still there"
[[ -f /var/lib/short/short.db ]] || fail "the removal deleted the data"
echo "ok: removed, and the data is still there"
