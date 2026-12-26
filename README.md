# AlGod

A self-hosted web platform for programming exams and competitions. Teachers write problems and build exams, students submit code in the browser, and the server compiles, runs and grades it in an isolated sandbox.

AlGod is for professors, universities, schools and learning platforms that want HackerRank-style exams without paying for a commercial platform.

> **Status: planning.** v2 is a rewrite from scratch and has no application code yet. The documents below describe what will be built.

## Planned for v2

- Problems with weighted evaluation cases, reused across exams
- Exams with a password, time windows, attempt limits and weighted questions
- C++ submissions compiled and graded on the server, with nothing to install on the student's computer
- Best, last or average attempt scoring, set per installation
- Live ranking for competitions, with nicknames and an optional freeze
- Grade reports with CSV export, and per-exam activity logs
- An official MCP server, so teachers can prepare problems and exams with an AI assistant
- English and Brazilian Portuguese
- WCAG 2.2 AA accessibility

## How it will be installed

Each release will offer a bundle for Linux (x64 and ARM64) and container images on Docker Hub and GitHub's registry. Both start with Docker Compose, which also works with Docker Desktop on Windows and macOS. A single trial image will let you try AlGod with one command, but it isn't meant for real exams.

## Documentation

- [Business requirements](docs/BRD.md): features, rules and open decisions
- [Tech stack](docs/TECH-STACK.md): architecture, technology choices and pinned versions
- [Sandbox prototype](https://github.com/renatorroliveira/algod/blob/feat/sandbox-prototype/prototypes/sandbox/REPORT.md): how the isolation of student code was tested, and the results

## Stack

React and React Aria Components on the frontend, Rust with Tokio and Axum on the backend, PostgreSQL for storage, and Docker containers for the sandbox.

## Legacy version

v1 is a PHP application from 2013, kept for reference in the [`v1-legacy`](https://github.com/renatorroliveira/algod/tree/v1-legacy) branch. It is unmaintained and has known security holes, so don't deploy it.

## License

[GNU General Public License v3.0](LICENSE)
