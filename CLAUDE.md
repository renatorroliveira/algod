# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

AlGod is a self-hosted web platform for programming exams and competitions, for professors, schools and learning platforms that don't want to pay for a commercial one. `main` holds v2, a rewrite with its own git history.

**Status: planning.** There is no application code yet, only documents and the sandbox prototype below. When more tooling lands, document its commands here in the same change, including how to run a single test.

- [docs/BRD.md](docs/BRD.md): what v2 must do. Requirements have stable IDs; use them in commits, tests and docs.
- [docs/TECH-STACK.md](docs/TECH-STACK.md): how it is built, with pinned versions and the reason for each choice.

Items marked **Proposed** in either document, and the open decisions in the BRD, are not approved by the owner. Ask before building on one. If code and documents disagree, raise it instead of silently picking one.

## The sandbox prototype

`prototypes/sandbox/` compiles and runs hostile C++ in Docker. Its [README](prototypes/sandbox/README.md) explains the parts and the [report](prototypes/sandbox/REPORT.md) has the results. Run these in that folder:

```sh
images/build.sh                                                                # sandbox images, before the first run
cargo test --workspace                                                         # unit tests, no Docker needed
cargo test -p sandbox-runner frames                                            # some of them, by name
cargo run --release -p sandbox-runner -- suite --share-container               # all attacks and checks
cargo run --release -p sandbox-runner -- suite --share-container --only fork   # one of them
cargo clippy --workspace --all-targets -- -D warnings
node scripts/check-crate-ages.mjs                                              # after any change to Cargo.lock
```

**Never rename or copy the files in `programs/` to `.cpp`, and don't open them with a language server.** They attack compilers: one made `clangd` take more than 15 GB of memory in seconds. After changing `launcher/`, `protocol/` or `images/`, build the images again before running the suite. `--share-container` is the accepted design, one container for each submission. Without it, the suite misses what one case could leave for the next.

## The v1 reference

The legacy PHP app is on the `v1-legacy` branch, which shares no history with `main`. Read it without switching branches:

```sh
git show origin/v1-legacy:CLAUDE.md
git show origin/v1-legacy:application/controller/TestTrialBS.php | iconv -f latin1 -t utf-8
```

Use it to understand behavior. Don't port its code: it has known security holes, listed in its own CLAUDE.md. Never merge the two branches.

## Architecture rules

These hold across the whole codebase. Details are in the tech stack document.

- **One origin.** The Rust backend serves both the API and the built frontend. The API lives under `/api/v1`. Any other `/api/*` path returns a JSON 404, and everything else goes to the static files. Never add CORS headers.
- **The server is the authority.** Roles, exam passwords, time windows and attempt limits are checked in the backend on every request. v1 didn't check the password, time window or attempt limit on submission, and several pages could be read without signing in.
- **Student code is hostile.** It is compiled and run only inside sandbox containers. Only the separate runner process gets the Docker socket, never the web server; the trial image is the one documented exception. Expected outputs never enter a container.
- **Every submission is stored** and never overwritten. Scores are derived from them. Only anonymization (GEN-06 in the BRD) removes data.
- **The API contract is the Rust code.** The OpenAPI document and the frontend types are generated from it. Never edit them by hand.
- **AI assistants get less than their teacher.** The MCP server is a thin API client. Its limits are enforced in the backend, and a new API operation is closed to assistant tokens until it is explicitly allowed. Never send these tokens the name, nickname, e-mail or IP address fields, and never let them change a published exam or anything it uses.
- **All text is translated.** Every user-visible string, including backend messages and e-mails, exists in English and Brazilian Portuguese in the same change. The only exception is MCP tool descriptions, which are English for the model. API errors carry a stable `code`; clients never match on message text.
- **WCAG 2.2 AA is a release requirement**, not a later pass. Use React Aria Components for interactive elements instead of building custom ones.

## Toolchain and dependencies

- Develop for Rust 1.99.x and Node.js 26.x, on their latest patch. Don't use features of newer versions.
- Pin exact versions: no `^`, `~` or `latest`. In `Cargo.toml`, write `=1.2.3`, because a bare `1.2.3` accepts newer versions. Pin container images by digest.
- Never use a version published less than 15 days ago. Check the publish date in the registry before adding or upgrading anything. This covers indirect dependencies, container images and GitHub Actions, but not Rust and Node.js themselves. Only an urgent security fix may skip it, with the owner's approval.
- Cargo on Rust 1.99 can't enforce that rule: it ignores `global-min-publish-age`. Check `Cargo.lock` after every change to it.
- Use pnpm only, never npm or yarn.
- Commit `pnpm-lock.yaml` and `Cargo.lock`.

## Branches

- `main`: v2.
- `feat/sandbox-prototype`: the prototype of the sandbox (tech stack, section 5), with its report and commands. Not part of `main`.
- `v1-legacy`: the old app, frozen.
- `gh-pages`: reserved for the product's website. Don't delete it or use it for anything else.

## Commits

Use short Conventional Commits messages.
