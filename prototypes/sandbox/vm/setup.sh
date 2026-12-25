#!/bin/sh
# Runs inside the test machine, as the user "tester". Expects gvisor.tar.zstd in
# the home folder. Installs Docker, the same Docker without root, and gVisor.
set -eu
docker=5:29.9.3-1~debian.13~trixie        # published 2026-11-03
containerd=2.4.2-3~debian.13~trixie       # published 2026-10-20
gvisor=8550a08e09926743e0973073ee0b15d2af3fb32e749dbf4b892c7cd76bdd9d5f57c43faffb602bd8e663c5c4004505c1e11281790fbbbe3fa00b5f34e4604aaf  # release 20261130.0
docker_key=9DC858229FC7DD38854AE2D88D81803C0EBFCD88

curl -fsSL https://download.docker.com/linux/debian/gpg -o docker.asc
gpg --show-keys --with-colons docker.asc | grep -q "^fpr:*$docker_key:" || { echo 'unexpected Docker key'; exit 1; }
sudo install -m 644 docker.asc /etc/apt/keyrings/docker.asc
echo 'deb [arch=amd64 signed-by=/etc/apt/keyrings/docker.asc] https://download.docker.com/linux/debian trixie stable' |
    sudo tee /etc/apt/sources.list.d/docker.list >/dev/null
sudo apt-get update -q
sudo DEBIAN_FRONTEND=noninteractive apt-get install -yq --no-install-recommends \
    "docker-ce=$docker" "docker-ce-cli=$docker" "docker-ce-rootless-extras=$docker" "containerd.io=$containerd"
sudo usermod -aG docker tester

echo "$gvisor  gvisor.tar.zstd" | sha512sum -c
sudo tar --zstd --no-same-owner -xf gvisor.tar.zstd -C /usr/local/bin
sudo /usr/local/bin/runsc install
sudo systemctl restart docker

# Without this, the user's services stop when the session ends.
sudo loginctl enable-linger tester
export XDG_RUNTIME_DIR=/run/user/$(id -u)
dockerd-rootless-setuptool.sh install
/usr/local/bin/runsc install --config_file "$HOME/.config/docker/daemon.json" --rootless=true || true
systemctl --user restart docker
