#!/bin/sh
# Before the files are installed: make the user the service runs as.
set -e
getent group short >/dev/null || groupadd --system short
getent passwd short >/dev/null || useradd --system --gid short \
    --home-dir /var/lib/short --no-create-home --shell /usr/sbin/nologin short
