# Sandbox prototype

Compiles and runs C++ from people nobody trusts, in Docker containers that are used once. It answers questions S-1, S-2 and S-3 of [TECH-STACK.md](../../docs/TECH-STACK.md). The answers are in [REPORT.md](REPORT.md).

It is a prototype: no queue, no database, no grading. What proves right moves to the real runner.

> **Don't open the folder `programs/` in an editor with C++ support.** The files are attacks on compilers, and editors compile what they open. That is why their names end in `.cpp.txt`: with `.cpp`, one of them made `clangd` take more than 15 GB of memory in seconds.

## Parts

| Folder      | What it is                                                                                                                               |
| ----------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `launcher/` | The first process of every container. Receives a job, runs it under limits, measures it and reports. A static program of about 500 KB    |
| `runner/`   | Outside the containers. Creates them through Docker, sends the job, reads the answer without trusting it, and removes them                |
| `protocol/` | The messages between the two                                                                                                             |
| `images/`   | One image to compile (GCC and the launcher), one to run (only the launcher), and the list of system calls a student's program may use     |
| `programs/` | Ordinary student programs in `good/`, attacks in `hostile/`. The first lines of each file say what it tries and how it must end           |
| `vm/`       | A disposable virtual machine with Docker, rootless Docker and gVisor, to try the attacks somewhere that doesn't matter                   |
| `scripts/`  | The check that no crate is younger than 15 days                                                                                          |

## How a submission runs

1. The runner starts a container from the compile image and sends the source to the launcher's standard input.
2. The launcher runs `g++` under limits and sends back the program or the compiler's messages.
3. The runner starts a container from the run image and sends the program and the case's input. With `--share-container`, one container receives all the cases.
4. The launcher keeps the program in memory, runs it once for each case it received and sends back what it printed, how it ended and what it used.
5. The runner removes the container.

No file is ever copied in or out: everything is bytes with a length in front, over the container's standard streams.

## Commands

Needs Docker and Rust 1.99. Run them in this folder.

```sh
images/build.sh                                                                     # build both images first
cargo run --release -p sandbox-runner -- try programs/good/sum.cpp.txt --input '3 4'
cargo run --release -p sandbox-runner -- suite --share-container                    # all test programs and checks
cargo run --release -p sandbox-runner -- suite --share-container --only fork-bomb   # one of them
cargo run --release -p sandbox-runner -- class --share-container                    # 60 submissions at once
cargo run --release -p sandbox-runner -- neighbor                                   # how much attacks slow others down
cargo run --release -p sandbox-runner -- sweep                                      # remove what a crashed runner left
cargo test --workspace                                                              # unit tests, without Docker
cargo clippy --workspace --all-targets -- -D warnings
node scripts/check-crate-ages.mjs                                                   # after any change to Cargo.lock
```

Options for `try`, `suite`, `class` and `neighbor`: `--share-container` runs all cases of a submission in one container, which is the accepted design, `--runtime runsc` uses gVisor, `--docker-filter` uses Docker's list of system calls instead of ours, and `--slots` sets how many containers run at the same time. `--instance` names the runner: `suite` and `sweep` remove leftovers of the same name only.

## The test machine

```sh
mkdir ~/algod-vm && cd ~/algod-vm
curl -fLo disk.qcow2 https://cloud.debian.org/images/cloud/trixie/20261208-2686/debian-13-genericcloud-amd64-20261208-2686.qcow2
curl -fLO https://storage.googleapis.com/gvisor/releases/release/20261130.0/x86_64/gvisor.tar.zstd
echo '8414e44f0a07f15e304020fdeae453fd4bccd68c4956172c77692fc4fb6431245414283335fab49c2d8ab4fd1ccec62324910a0bb743496b7eb3d5277e35e8dd  disk.qcow2' | sha512sum -c
```

It needs `/dev/kvm`, 12 GB of memory, Docker and an SSH client. In this folder:

```sh
vm/start.sh ~/algod-vm                               # start it; docker stop algod-proto-vm stops it
tar -cf - -C ~/algod-vm gvisor.tar.zstd -C "$PWD/vm" setup.sh | vm/ssh.sh ~/algod-vm 'tar -xf -'
vm/ssh.sh ~/algod-vm ./setup.sh                      # only the first time

# Copy the images, the runner and the programs, then run the suite
docker save algod-proto-cpp-compile algod-proto-cpp-run | vm/ssh.sh ~/algod-vm 'docker -H unix:///var/run/docker.sock load'
RUSTFLAGS='-C target-feature=+crt-static' cargo build --release -p sandbox-runner --target x86_64-unknown-linux-gnu
tar -cf - programs -C target/x86_64-unknown-linux-gnu/release sandbox | vm/ssh.sh ~/algod-vm 'tar -xf -'
vm/ssh.sh ~/algod-vm 'DOCKER_HOST=unix:///var/run/docker.sock ./sandbox suite --share-container'
```

Rootless Docker listens on `unix:///run/user/1000/docker.sock` and has its own images.
