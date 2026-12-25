#!/bin/sh
# Runs a command in the test machine. Usage: ssh.sh FOLDER COMMAND
# Goes through `docker exec`, because a published port stops working when other
# projects on the same host recreate their networks.
set -eu
folder=$1
shift
exec ssh -q -i "$folder/key" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ServerAliveInterval=15 \
    -o ProxyCommand="docker exec -i algod-proto-vm bash -c 'exec 3<>/dev/tcp/127.0.0.1/2222; cat <&3 & cat >&3; kill \$!'" \
    tester@algod-proto-vm "$@"
