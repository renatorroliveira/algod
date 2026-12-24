# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

AlGod is a self-hosted web platform for programming exams and competitions, for professors, schools and learning platforms that don't want to pay for a commercial one. `main` holds v2, a rewrite with its own git history.

**Status: planning.** There is no application code yet, only documents, so there are no build, lint or test commands. When the first tooling lands, document its commands here in the same change, including how to run a single test.

- [docs/BRD.md](docs/BRD.md): what v2 must do. Requirements have stable IDs; use them in commits, tests and docs.
- [docs/TECH-STACK.md](docs/TECH-STACK.md): how it is built, with pinned versions and the reason for each choice.

Items marked **Proposed** in either document are not approved by the owner. Ask before building on one. If code and documents disagree, raise it instead of silently picking one.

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
- **Student code is hostile.** It is compiled and run only inside sandbox containers. The web server never gets access to the Docker socket (a separate runner process has it, still Proposed), and expected outputs never enter a container.
- **Every submission is stored** and never overwritten. Scores are derived from them.
- **All text is translated.** Every user-visible string, including backend messages and e-mails, exists in English and Brazilian Portuguese in the same change. API errors carry a stable `code`; clients never match on message text.
- **WCAG 2.2 AA is a release requirement**, not a later pass. Use React Aria Components for interactive elements instead of building custom ones.

## Dependencies

- Pin exact versions: no `^`, `~` or `latest`. In `Cargo.toml`, write `=1.2.3`, because a bare `1.2.3` accepts newer versions. Pin container images by digest.
- Never use a version published less than 15 days ago. Check the publish date in the registry before adding or upgrading anything. Only an urgent security fix may skip this, with the owner's approval.
- Use pnpm only, never npm or yarn.
- Commit `pnpm-lock.yaml` and `Cargo.lock`.

## Commits

Use short Conventional Commits messages.
