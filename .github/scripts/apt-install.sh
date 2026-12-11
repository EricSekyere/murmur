#!/usr/bin/env bash
# Install apt packages on a hosted runner without hanging on a dead mirror.
#
# The runners resolve archive.ubuntu.com through azure.archive.ubuntu.com,
# which intermittently stops answering. apt spends ~40s retrying it, falls
# back to the canonical archive, and has been observed to stall there until
# the job is killed. Repoint at the canonical host, bound every fetch, and
# retry the operation rather than waiting on a single attempt.
set -euo pipefail

for f in /etc/apt/apt-mirrors.txt /etc/apt/sources.list; do
    if [ -f "$f" ]; then
        sudo sed -i 's|azure\.archive\.ubuntu\.com|archive.ubuntu.com|g' "$f"
    fi
done

# Some Ubuntu 26.04 machines boot with this file empty
# (actions/runner-images#15501). apt then sees no Ubuntu archive at all, and
# every package fails with "Unable to locate package". Write back the stock
# source cloud-init meant to write.
ubuntu_sources=/etc/apt/sources.list.d/ubuntu.sources
if [ -f "$ubuntu_sources" ] && [ ! -s "$ubuntu_sources" ]; then
    codename=$(. /etc/os-release && echo "$VERSION_CODENAME")
    echo "::warning::$ubuntu_sources is empty; restoring the Ubuntu archive for $codename"
    sudo tee "$ubuntu_sources" >/dev/null <<SOURCES
Types: deb
URIs: http://archive.ubuntu.com/ubuntu/
Suites: $codename $codename-updates $codename-backports $codename-security
Components: main universe restricted multiverse
Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg
SOURCES
fi

sudo tee /etc/apt/apt.conf.d/99-ci-timeouts >/dev/null <<'CONF'
Acquire::Retries "3";
Acquire::http::Timeout "30";
Acquire::https::Timeout "30";
CONF

attempt() {
    local n=1
    until "$@"; do
        if [ "$n" -ge 3 ]; then
            echo "::error::apt failed after $n attempts: $*"
            return 1
        fi
        echo "::warning::apt attempt $n failed, retrying: $*"
        n=$((n + 1))
        sleep $((n * 5))
    done
}

attempt sudo apt-get update
attempt sudo apt-get install -y "$@"
