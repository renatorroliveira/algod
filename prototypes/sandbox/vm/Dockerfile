# QEMU for the test machine, so nothing has to be installed on the host.

# debian:13.7-slim, published 2026-11-05
FROM debian@sha256:a72b4433de1cf7d6bae0c4cee74d0547f58601a643b3375f070c51600d63b6b2
# Packages as they were on 2026-12-05, always the same ones
RUN rm -f /etc/apt/sources.list.d/* \
    && echo 'deb [check-valid-until=no] http://snapshot.debian.org/archive/debian/20261205T000000Z trixie main' > /etc/apt/sources.list \
    && apt-get update \
    && apt-get install -y --no-install-recommends genisoimage qemu-system-x86 qemu-utils \
    && rm -rf /var/lib/apt/lists/*
