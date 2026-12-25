# Sandbox prototype: report

Answers S-1, S-2 and S-3 of [TECH-STACK.md](../../docs/TECH-STACK.md). Measured on 2026-12-24.

| Question                                | Answer                                                                                               |
| --------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| S-1: does the sandbox hold?             | On Docker and rootless Docker, yes: every test passes. **On gVisor, no**, so it was left out          |
| S-2: is one container per case fast?    | Not enough. One container per submission is 2 to 3.5 times faster                                    |
| S-3: do the limits work without root?   | Yes, with systemd. Without it Docker ignores them, and the runner refuses to start                   |

The three decisions that came out of it are at the end.

## S-1: does it hold?

The suite has 74 tests: 37 programs that attack while running, 14 that attack the compiler, 12 ordinary student programs that must keep working, and 11 checks of the runner, such as a launcher that lies or a job that is abandoned.

| Setup                                  | One container per case | One container per submission |
| -------------------------------------- | ---------------------- | ---------------------------- |
| Docker                                 | 74 of 74               | 74 of 74                     |
| Rootless Docker                        | 74 of 74               | 74 of 74                     |
| Docker on a real desktop computer      | not run                | 74 of 74                     |
| Docker, without our system call filter | 72 of 73               | 70 of 73                     |
| gVisor on Docker                       | 68 of 74               | 67 of 74                     |
| gVisor on rootless Docker              | doesn't start          | doesn't start                |

In no setup did a program reach the network or a file of the server, or gain a privilege on it. The tests with one container per case also ran programs side by side, and none saw another. One test doesn't apply without our filter, hence the 73.

**Our own system call filter is necessary for student programs.** With Docker's filter, a program can end the launcher, and one case can leave shared memory for the next. The compiler runs under Docker's filter, because it needs many more system calls. The student's program doesn't run there, only the compiler reading their code.

**gVisor failed these tests:**

- A program can end the launcher. A fork bomb ends gVisor itself.
- Processes aren't limited: one program created 1000.
- One case can leave files in `/tmp` for the next.
- A 32-bit system call didn't end the program, as our filter does on plain Docker. The call returned nothing useful.
- A program can open gVisor's own versions of two devices, `/dev/net/tun` and `/dev/fuse`.
- A program that fills the kernel's memory tables was stopped by the time limit, not the memory limit. gVisor reported 33 GB for it on a machine with 12, so its memory numbers can't be trusted.

On gVisor, the launcher also can't see the processor time of child processes while they run, so programs and compilers that use them continue until the longer limit in real time. All of this stayed inside the container, and the runner copes with it.

**What these tests don't measure is gVisor's purpose:** it stands between the program and the server's kernel, so a flaw in the kernel is harder to reach. The limits tested here are weaker on gVisor. The protection against unknown kernel flaws is stronger.

**gVisor on rootless Docker** can't create its cgroup. If told to ignore cgroups, it starts without a memory limit: a program limited to 256 MB took more than 5 GB in 4 seconds.

## S-2: is it fast enough?

A class of 60 submits at the same moment. Each submission includes `<bits/stdc++.h>` and has 10 cases. The time is until the last result.

| Setup                                     | One container per case | One container per submission |
| ----------------------------------------- | ---------------------- | ---------------------------- |
| Desktop with 24 processors, 12 at a time  | 25.7 s                 | 11.8 s                       |
| The same, 24 at a time                    | not run                | 8.5 s                        |
| VM with 8 processors, Docker, 8 at a time | 63.4 s                 | 18.2 s                       |
| The same, rootless Docker                 | 61.5 s                 | 18.8 s                       |
| The same, gVisor                          | not run                | 29.0 s                       |

- With our filter, none of the marks that a test leaves behind reached the next case. A program can still learn how many processes earlier cases created, because process numbers keep growing. That reveals nothing about the expected answers.
- On the desktop, a submission alone takes between 0.2 and 1.1 seconds for most of the ordinary programs. The heaviest, with much of the C++20 library, took 3. Nearly all of it is the compiler.
- While starting many containers, the VM spent about a quarter of its time waiting for the disk, so a fast disk helps.
- These are single runs, and the desktop had other work to do. Read them as a scale.

## S-3: do the limits work without root?

The same programs were stopped with and without root:

| Limit                                       | Test                                                    | Result                     |
| ------------------------------------------- | ------------------------------------------------------- | -------------------------- |
| Processor time: 2 s, compiler 10 s          | `run-endless-loop`, `compile-endless-constant`          | stopped                    |
| Real time: 6 s, compiler 30 s               | `run-sleep`, `compile-include-terminal`                 | stopped                    |
| Memory: 256 MB, compiler 512 MB             | `run-memory-heap` and 4 others, `compile-template-bomb` | stopped                    |
| Processes: 32                               | `run-zombies`, `run-fork-bomb`                          | 30 children, no more       |
| Processors: 1                               | `run-many-processors`                                   | 4 threads got 1.0 to 1.1   |
| Output: 1 MB, compiler's messages 64 KB     | `run-output-flood`, `compile-warning-flood`             | stopped, messages cut      |
| Open files: 64                              | `run-many-descriptors`                                  | 61 besides the usual three |
| Compiled program: 16 MB                     | `compile-large-program`                                 | refused                    |
| Source: 256 KB                              | `source-too-long`                                       | refused                    |

The compiler's work folder is limited to 64 MB. A program of 1 GB didn't compile, but the test doesn't record which limit stopped it.

Rootless Docker needs cgroup v2, systemd, and the processor, memory and process controllers delegated to the user. Debian 13 does all of that by itself. According to Docker, some distributions don't delegate the processor. The runner asks Docker about each limit before working, and refuses if one is missing. Systems without systemd, such as Gentoo with OpenRC, must use normal Docker.

## What the design became

- **A launcher inside every container.** A static program of about 500 KB receives the job, runs it once for each case under limits, and reports. No file enters or leaves a container, which removes the kind of flaw Judge0 had. The run image contains nothing else.
- **Nothing from a container is trusted**, not even the launcher's reports. A program that took over the launcher could lie about its own result or make the job fail as a platform error, but reach nothing else.
- **Telling platform failures from student errors was the hardest part**, because a platform failure never costs an attempt (SUB-11). Reviews and tests found several tricks to cause one: shrinking the launcher's own limits, sending it a fake crash signal, writing a program the kernel refuses to start. Each is now a test. Two doubtful cases are tried once more before the code gets the blame: running out of memory in a way that ends the container, and a compiler that reaches its limit in real time.
- **The main time limit counts processor time**, of all processes together. It is fairer than real time, but not immune to load: the same compilation took 48% more processor time with 24 containers than with 12.
- **Docker's log is off.** Otherwise everything a program prints goes to the server's disk.
- **Containers end by themselves** if the runner dies. The `sweep` command removes them.
- **Decimals always use a point.** The run image has no locales, so `setlocale(LC_ALL, "Portuguese")` changes nothing. With a Brazilian one, correct answers would print a comma and fail.

## What to keep in mind

- **Attacks slow the server down.** Sandboxes have low priority, but a normal container beside endless programs still took 1% to 64% longer at the median of each measurement, and up to 90% longer in the worst run. The results vary too much to recommend a number of slots. Test it on the real server, and count 512 MB of memory for each slot.
- **Teachers should leave a margin in time limits**, for the reason above. No test runs a correct program close to its limit on a busy server.
- **Never open `programs/` in an editor with C++ support.** During this work, one file made `clangd` take more than 15 GB of memory in seconds. The names end in `.cpp.txt` to prevent it.
- **The official GCC image is rebuilt often.** The current one was one day old, so the pinned one came from the history of `docker-library/repo-info`.
- **Cargo chose six crates younger than 15 days.** `scripts/check-crate-ages.mjs` found them, and is ready for CI.

## Not covered

- Unknown flaws in the Linux kernel. Rootless Docker and a separate machine are the protection against those.
- ARM64, Docker Desktop (S-5), and programs that spy on others by measuring time.
- The queue, the database and grading. The prototype has none.
- A correct program on a server so busy that it reaches the 6 seconds of real time. Today it gets the blame at once.
- For the real runner: remove leftovers from time to time and not only on command, test itself with a known program before taking jobs, and stop retrying a submission that keeps failing (SUB-14).

## Decisions

The owner accepted the three recommendations on 2026-12-25. The [BRD](../../docs/BRD.md) and [TECH-STACK.md](../../docs/TECH-STACK.md) already include them.

**1. Where should real exams run?** TECH-STACK.md proposed rootless Docker, optional gVisor, and a separate machine when students are not trusted. Recommended after the tests:

- Rootless Docker as the documented default for real exams, with normal Docker supported.
- A separate machine as advice, as already proposed.
- **No gVisor in 2.0.0.** It needs normal Docker, was slower, and brings its own exceptions to handle. The price is real: installations open to the public lose a layer against unknown kernel flaws. A separate machine limits the damage of such a flaw, but doesn't prevent it. gVisor can come back later as an option, and the runner would then have to check its limits too, because today it only asks Docker.

**2. Does code that passes a limit while compiling use an attempt?** Compile errors don't, by default (SUB-09). Exceeded limits do (SUB-10). The BRD didn't say which one this is.

Recommended:

- **Too much time or memory uses an attempt.** Otherwise an attack on the compiler can be repeated for free. The heaviest ordinary program here needed 2.8 s, and its largest process 334 MB, of 10 s and 512 MB. A student without bad intentions could be affected by heavier code than that, or by a server so overloaded that the compiler can't finish in 30 seconds, or has no memory left, twice in a row.
- **A program that is too large counts as a compile error.** It costs the server little, and is an easy mistake: `int memo[3000][3000] = {-1};` alone makes a program of 34 MB, and the limit is 16.

**3. Is the right answer accepted if the program returns a code other than 0?** SUB-10 said that crashes use an attempt, but not whether this is a crash.

Recommended: accept it, and call it a crash only when a signal ends the program. Beginners write `return 1;` without meaning an error, and a program that really failed rarely prints the right answer. Programming contests usually don't accept it.

**Design changes, also accepted:** the tests support one container per submission and our filter for student programs. Processor time as the main limit, and a launcher instead of commands run in the container, are design choices that worked.

The raw results and the logs are in `results/`.
