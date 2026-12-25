#!/bin/sh
# Starts the test machine. Usage: start.sh FOLDER, where the folder has disk.qcow2,
# the Debian cloud image. Then use ssh.sh to run commands in it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
folder=$(cd "$1" && pwd)
docker build -q -t algod-proto-qemu "$here" >/dev/null
[ -f "$folder/key" ] || ssh-keygen -q -t ed25519 -N '' -C algod-sandbox -f "$folder/key"
sed "s|SSH_KEY|$(cat "$folder/key.pub")|" "$here/user-data" >"$folder/user-data"
echo 'instance-id: algod-sandbox' >"$folder/meta-data"
docker run -d --rm --name algod-proto-vm --user "$(id -u):$(id -g)" \
    --device /dev/kvm --cap-drop ALL --security-opt no-new-privileges \
    -v "$folder:/vm" -w /vm algod-proto-qemu sh -euc '
        genisoimage -quiet -output seed.iso -volid cidata -joliet -rock user-data meta-data
        [ -f machine.qcow2 ] || qemu-img create -q -f qcow2 -b disk.qcow2 -F qcow2 machine.qcow2 40G
        exec qemu-system-x86_64 -enable-kvm -cpu host -smp 8 -m 12G -nographic -serial file:console.log -monitor none \
            -drive file=machine.qcow2,if=virtio,discard=unmap -drive file=seed.iso,if=virtio,media=cdrom,readonly=on \
            -nic user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:2222-:22'
