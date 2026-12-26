# AlGod v2: Tech Stack

| Field        | Value                                                    |
| ------------ | -------------------------------------------------------- |
| Status       | Draft v0.5. High-level strategy, no application code yet |
| Owner        | Renato Oliveira                                          |
| Last updated | 2026-12-25                                               |
| Requirements | [BRD.md](BRD.md)                                         |

Versions and publish dates come from the npm registry, crates.io, nodejs.org and Docker Hub on 2026-12-23. Requirement IDs such as `SUB-03` refer to the BRD.

The owner accepted every choice in section 1 and the libraries in section 11. In section 5, the owner accepted where the sandbox runs, one container for each submission, the launcher, our own list of system calls for student programs, processor time as the main limit, and the rules for what uses an attempt, except OD-11 in the BRD. Other details are the current plan and can change as section 13 proves or disproves them. Items marked **Proposed** still need the owner's approval.

## 1. Summary

| Layer         | Choice                                                                                                        |
| ------------- | ------------------------------------------------------------------------------------------------------------- |
| Frontend      | React 19, React Aria Components, TypeScript, Vite, Tailwind CSS 4                                             |
| Theme         | A11y Matrix, dark only in the first release                                                                   |
| Accessibility | WCAG 2.2 level AA                                                                                             |
| Packages      | pnpm, exact versions at least 15 days old                                                                     |
| Backend       | Rust 1.99, Tokio, Axum                                                                                        |
| API           | REST with JSON under `/api/v1`. Rust code is the source; OpenAPI and the frontend types are generated from it |
| AI assistants | Official MCP server in TypeScript, published on npm as `@algodplatform/mcp`                                   |
| HTTP          | One origin, gzip for text, keep-alive, HTTP/2                                                                 |
| Database      | PostgreSQL 19 through SQLx                                                                                    |
| Sandbox       | One-use Docker containers, controlled by a separate runner process                                            |
| Languages     | English and Brazilian Portuguese, frontend and backend                                                        |
| Hosting       | Self-hosted: downloadable bundle or container images, both started with Docker Compose                        |
| Releases      | GitHub Actions, published on GitHub, Docker Hub, GHCR and npm                                                 |

## 2. Architecture

```
Browser
   |  HTTPS, one origin (HTTP/2 or HTTP/1.1 keep-alive)
   v
+--------------------------------------+
| algod-server (Rust, Axum)            |
|   /api/v1/*   JSON API               |
|   /api/*      JSON 404               |
|   the rest    static frontend, gzip  |
+--------------------------------------+
   |  SQL
   v
+--------------------------------------+
| PostgreSQL: data + submission queue  |
+--------------------------------------+
   ^  SQL: claim a job, store the output
   |
+--------------------------------------+
| algod-runner (Rust)                  |
|   the only process with Docker access|
+--------------------------------------+
   |  Docker API
   v
 [compile container] -> [run container, all cases]
   no network, no host files, destroyed after use
```

The MCP server isn't in the diagram because it runs on teachers' computers. To `algod-server`, it is another API client (section 4).

**Why two processes.** Docker's documentation says only trusted users should control the daemon, and warns specifically about web servers that create containers through its API. If `algod-server` had the Docker socket, one bug in a public endpoint could give an attacker root on the host. The runner has no open port, takes work only from the queue, and can move to another machine when load requires it.

Both binaries share one Cargo workspace and the grading code. The trial image (section 10) is the only exception to this separation.

## 3. Database: PostgreSQL or MongoDB

What AlGod stores:

| Data                                | Shape                                             | Main access                 |
| ----------------------------------- | ------------------------------------------------- | --------------------------- |
| Users, disciplines, problems, exams | Fixed fields that reference each other            | Lists with filters, lookups |
| Exam questions                      | Many-to-many link with number and weight          | Always read with both sides |
| Attempts                            | Large in number; reference user, exam and problem | Limits, scoring, reports    |
| Results per case                    | Small list for each attempt                       | Read with the attempt       |
| Evaluation case values              | Ordered list of value and type                    | Read whole, by problem      |
| Source code                         | Text of a few kilobytes                           | Read with the attempt       |
| Activity log                        | Append-only events                                | By exam and student         |

How each database fits:

| Need                                                           | PostgreSQL                                                    | MongoDB                                                                                                                                                                     |
| -------------------------------------------------------------- | ------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Grade reports across attempts, questions, weights and students | Joins and aggregates, its core strength                       | Possible with aggregation pipelines, harder to write and check                                                                                                              |
| No orphan attempts, no problem twice in one exam               | Foreign keys and unique constraints                           | Unique indexes, but no foreign keys: the application must guarantee references                                                                                              |
| Attempt limit when a student submits twice at once             | Row locks and transactions on any installation                | An atomic update can hold the counter, but saving the counter and the submission together needs a transaction, which requires a replica set even for one professor's server |
| Submission queue                                               | `FOR UPDATE SKIP LOCKED`, documented for queue-like tables    | Atomic find-and-update                                                                                                                                                      |
| Lists of typed values                                          | `jsonb` column                                                | Native documents, its main advantage here                                                                                                                                   |
| Rust support                                                   | SQLx, which checks queries against the schema at compile time | Official driver, no compile-time query checks                                                                                                                               |
| License                                                        | PostgreSQL License, OSI-approved                              | SSPL, not OSI-approved; an awkward dependency for a GPL project that others host                                                                                            |

**Decision: PostgreSQL 19.** The data is relational: almost every feature reads several entities together, and the grade report is one large join. The only document-shaped parts, evaluation case values and results per case, fit in `jsonb` columns. MongoDB would move integrity checks into our code and make small installations harder to run, with no feature that needs it.

SQLx rather than an ORM: it is the most downloaded of the three main options (SQLx, Diesel, SeaORM), is async, and keeps the report queries in plain SQL.

## 4. HTTP server

| Concern        | Strategy                                                                                                                                                                                                                               |
| -------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Routing        | `/api/v1/*` is the API. An unknown `/api/*` path returns a JSON 404, never the frontend's HTML.                                                                                                                                        |
| Static files   | Everything else comes from the built frontend. An unknown path returns `index.html` only for page navigation; a missing asset returns 404.                                                                                             |
| Compression    | Text assets are gzipped at build time and served with `ServeDir::precompressed_gzip`. API responses and `index.html` are gzipped on the fly. Images and fonts are left alone.                                                          |
| Caching        | Hashed assets: one year, `immutable`. `index.html` and the API: `no-store`.                                                                                                                                                            |
| Keep-alive     | On by default for HTTP/1.1, with idle and header timeouts so slow clients can't hold connections.                                                                                                                                      |
| HTTP/2         | Browsers only use it over TLS. `axum-server` with rustls negotiates HTTP/2 or HTTP/1.1 per connection.                                                                                                                                 |
| TLS            | Either the installation gives AlGod a certificate, or a reverse proxy terminates TLS and forwards to AlGod. Both are supported. Behind a proxy, `Host` and `Origin` must pass through unchanged, or the cross-site protection weakens. |
| Limits         | Body size, request timeout, and rate limits on sign-in, recovery and submission. A class often shares one IP address, so limits count by account where there is one.                                                                   |
| Client address | Taken from forwarded headers only when the request comes from a proxy listed in the settings. Otherwise logs would show the proxy, or an address the student made up.                                                                  |
| Shutdown       | Finish open requests before exiting, so an update doesn't drop a submission.                                                                                                                                                           |

**Same origin.** No CORS headers are ever sent. `CsrfLayer` from tower-http rejects cross-site writes using `Sec-Fetch-Site` and `Origin`. A strict Content Security Policy allows only the site's own scripts, styles and fonts, and forbids framing. CodeMirror and React Aria create style elements while running, which that policy blocks. So the server fills a new nonce into `index.html` on each request, and the frontend passes it to both libraries.

**Clients that aren't browsers.** The MCP server sends a token in the `Authorization` header and no cookie. A request is accepted with a session cookie or a token, never both.

**Sessions.** A random session ID in an `HttpOnly`, `Secure`, `SameSite=Lax` cookie, with the session stored in PostgreSQL. No JWT: server sessions can be ended at once, for example after a password change. Passwords use Argon2id.

### API contract: Rust code or Smithy

|                            | Rust code first                      | Smithy                                                                               |
| -------------------------- | ------------------------------------ | ------------------------------------------------------------------------------------ |
| Source of the contract     | Axum handlers, described with utoipa | A model in Smithy's own language                                                     |
| Rust server                | Plain Axum                           | Generated. smithy-rs calls all its interfaces unstable, and it brings its own router |
| TypeScript client          | Types from openapi-typescript        | Generated. smithy-typescript is in Developer Preview                                 |
| OpenAPI                    | Direct output                        | Converted, with some loss according to Smithy's documentation                        |
| Extra build tools          | None                                 | Java                                                                                 |
| Clients in other languages | Through OpenAPI generators           | Its strongest point                                                                  |

**Decision: Rust code first.** AlGod has two clients, the frontend and the MCP server. Both are TypeScript, live in the same repo and share the same generated types, so Smithy's main advantage doesn't apply yet, and its cost is depending on two generators that may change without notice. Revisit it if other systems need official clients in several languages. The OpenAPI document is committed, and CI fails when it doesn't match the code, so API changes show up in review.

### MCP server

The MCP server is the npm package `@algodplatform/mcp`, built with the official TypeScript SDK, version 2. The AI assistant starts it on the teacher's computer and talks to it through standard input and output. It calls the installation's API and holds no rules of its own.

**Signing in**

- A separate command, such as `npx @algodplatform/mcp@2.0.0 login https://algod.example.edu`, opens the browser. The teacher enters the password and approves, and AlGod returns the result to the waiting command.
- This is the standard OAuth flow for installed programs: authorization code with PKCE and a redirect to the teacher's own computer (RFC 8252).
- The MCP standard says servers that use standard input and output "SHOULD NOT" follow its own authorization rules and should "retrieve credentials from the environment". That is why signing in is a separate step, and the MCP server only reads the saved result.
- The command refuses addresses without HTTPS, except on the same computer, because the token would travel in the clear.
- Credentials are saved in a file only the user can read. The operating system's credential store would need a native library, which can't be bundled (see below).
- AlGod knows a single OAuth client and others can't register. That is not a barrier by itself, because any program can pretend to be this one. The protection is the password, the approval page and the limits below.
- Access tokens last minutes. Refresh tokens change on every use and end as MCP-08 describes. The database keeps only their hashes.

**Limits (MCP-04 to MCP-06)**

- All limits are enforced by `algod-server`, because anyone can modify a package on their own computer.
- An assistant's token works only on a short list of API operations. A new operation is closed to assistants until someone adds it to the list.
- For these tokens, the server leaves the name, nickname, e-mail and IP address fields out of every response, and sorts reports by student ID, because sorting by name would give hints about it.
- Submitted code is hostile text here too: a comment can carry instructions for the assistant. The package marks it as untrusted data, but that alone doesn't stop every assistant, so the real protection is what the token can't do.

**The package**

- Tools follow a teacher's tasks, such as "check this solution" or "summarize this exam", not one tool for each API operation.
- **Everything is bundled into the published files, with no runtime dependencies.** npm doesn't use our lockfile on teachers' computers, so any dependency left outside could be newer than the 15-day rule allows, in a program that holds their token.
- It has the same version number as AlGod. At startup it checks the installation's version and, if they don't work together, says which version to install.
- Tool descriptions are in English because they are written for the model, the one exception to the translation rule. All other text follows the teacher's language and is covered by the same CI check as the rest (section 7).
- It is built with Node.js 26 and also tested on 24, because teachers use the version they have.

## 5. Sandbox

Student code is treated as an attack, including at compile time. This design was built as a prototype and tested with 51 hostile programs. The [report](https://github.com/renatorroliveira/algod/blob/feat/sandbox-prototype/prototypes/sandbox/REPORT.md) has the results.

**Flow**

1. `algod-server` checks the exam rules and stores the submission and its queue entry in one transaction.
2. `algod-runner` claims the job.
3. A compile container receives the source and returns the program or the compiler's message.
4. A second container receives the program and the inputs of all the cases, and runs the program once for each case. It returns what each run printed, how it ended, and the time and memory it used.
5. The grading code compares the captured output with the expected output, by data type or as exact text (PRB-09), and records the result and score.

A teacher's test run (PRB-10) takes the same path, at lower priority than exam submissions, and records no score.

Expected outputs never enter a container, so a program can't read them.

One container for each submission, instead of one for each case, made a class of 60 between 2 and 3.5 times faster. With our list of system calls (below), none of the marks that the test programs left behind reached the next case.

**The launcher.** The first process of every container is a small program of ours. It talks to the runner through standard input and output, starts the compiler or the student's program, applies the limits and measures each run. No file enters or leaves a container. The runner trusts nothing that comes out of it, not even the launcher's reports.

**Isolation of every container**

- No network.
- Non-root user, all capabilities dropped, `no-new-privileges`.
- **System calls:** student programs run under our own list of allowed calls. With Docker's default list, a program could end the launcher or leave shared memory for the next case. The compiler runs under Docker's default, because it needs many more calls.
- Read-only filesystem. Only the compiler gets an in-memory work folder, of 64 MB.
- No mounted host folder, no Docker socket, no environment secrets. Docker's log is off, or everything a program prints would go to the server's disk.
- The images are pinned by digest. The one for compiling has GCC and the launcher, and the one for running has only the launcher.
- Destroyed after one submission.

**Limits.** These are the prototype's values, and the installation can change them (SUB-04). Each container also gets one processor and no swap.

| Limit          | Compiling                      | Running one case |
| -------------- | ------------------------------ | ---------------- |
| Processor time | 10 s                           | 2 s              |
| Real time      | 30 s                           | 6 s              |
| Memory         | 512 MB                         | 256 MB           |
| Processes      | 32                             | 32               |
| Output         | 64 KB of messages              | 1 MB             |
| Size           | Source: 256 KB. Program: 16 MB |                  |

The main time limit counts processor time, which is fairer than real time when the server is busy. The one in real time stops programs that only wait. Before taking jobs, the runner asks Docker whether it can limit memory, processor and processes and filter system calls, and refuses to start if it can't.

**What uses an attempt** (SUB-09 to SUB-11)

- A program ended by a signal is a crash. A code other than 0 isn't, so a right answer still counts.
- Passing the time or memory limit while compiling uses an attempt. Otherwise, attacking the compiler would be free.
- A program over the size limit counts as code that doesn't compile. It is an easy mistake: a global array with one initial value can be enough.
- Some cases can be the fault of the code or of an overloaded server. When a container ends for lack of memory, or the compiler reaches its limit in real time, the prototype tries once more and then counts it. When a program reaches its limit in real time, the prototype counts it at once. What the real runner does is still open (OD-11 in the BRD).

**Lessons from Judge0**, an open-source judge with three published escapes in 2024 (CVE-2024-28185, CVE-2024-28189, CVE-2024-29021):

- Files that come out of a container are hostile. So none do: the runner receives only messages of limited size, and never uses their content as a path or a command.
- Sandboxes must not reach internal services. That is why there is no network at all, not even to the database.

**Where it runs.** Containers share the host's kernel, so a kernel flaw can still break them.

- **Rootless Docker is the documented setup for real exams**, so an escape doesn't land as root. It needs cgroup v2 and systemd, with the processor, memory and process limits delegated to the user. Without them, Docker ignores the limits.
- **Normal Docker is supported.** It is the only choice on systems without systemd, such as Gentoo with OpenRC.
- **A separate machine for the runner is recommended** when students are not trusted.
- **gVisor is not supported in 2.0.0** (section 12).

**Left for the real runner**

- Remove leftover containers from time to time, not only on command.
- Test itself with a known program before taking jobs.
- Stop retrying a submission that keeps failing (SUB-14).

**C++.** The toolchain is the official GCC image. The standard is fixed with `-std=c++20` and shown to students. GCC 16's own default is the same standard with GNU extensions (`gnu++20`). The run image has no locales, so decimals always use a point, even in a program that asks for Portuguese.

## 6. Frontend

### 6.1 Layout

```
+-----------------+--------------------------------------------+
| Logo Name   [<] |                     Theme  Language  User  |  header, 56px
|-----------------+--------------------------------------------|
| | Home          |  main: the only area that scrolls          |
|   My exams      |    +------ max 1216px, centered ------+    |
|   Exams         |    | breadcrumbs                      |    |
|   Problems      |    | page title              actions  |    |
|   Disciplines   |    | description                      |    |
|                 |    |----------------------------------|    |
| --------------- |    | cards and sections               |    |
|   Settings      |    +----------------------------------+    |
+-----------------+--------------------------------------------+
  248px, or 56px showing only icons when collapsed
```

- The navigation rail takes the full height. The header sits to its right.
- Below 640px the parts stack: header, navigation, content.
- The menu shows only what the user's role allows. That is a convenience, not a security check (ACC-09).
- Every page has the same structure: a title block, then cards or an empty state.
- The first focusable element is a skip link. After navigation, focus moves to the page title and the document title changes.

The menu entries above are illustrative. On phones, a stacked menu pushes the content down, so check it with real content before settling on it.

### 6.2 Theme

The default is **A11y Matrix**, from the owner's [VS Code theme](https://github.com/renatorroliveira/vscode-a11ly-matrix-theme) (MIT). It is dark, with text between 7:1 and 14:1 against its background and no pure white.

| Role                                       | Color                             | Contrast on black |
| ------------------------------------------ | --------------------------------- | ----------------- |
| Background                                 | `#000000`                         |                   |
| Text                                       | `#d2d2d2`                         | 13.88             |
| Secondary text                             | `#b3b3b3`                         | 10.01             |
| Highlighted text and the current menu item | `#00f33e`                         | 13.88             |
| Links                                      | `#21a6ff`                         | 7.96              |
| Borders and controls                       | `#00ad2c`                         | 7.01              |
| Decorative borders                         | `#007a1f`                         | 3.80              |
| Focus ring                                 | `#ffb000`                         | 11.46             |
| Selection                                  | `#004913`                         | text on it: 7.07  |
| Buttons                                    | `#000000` with a `#00ad2c` border | text on it: 13.88 |
| Danger                                     | `#f48771`                         | 8.55              |
| Warning                                    | `#ffcb58`                         | 13.93             |
| Success                                    | `#89d185`                         | 11.52             |

Colors are CSS variables, so more themes can be added. A11y Matrix has no light version, so the first release is dark only, and a light theme comes later as its own design task. Windows High Contrast and reduced motion are respected from the start.

Fonts, self-hosted: Atkinson Hyperlegible Next for text and Intel One Mono for code.

### 6.3 Accessibility

The baseline is **WCAG 2.2 AA** (GEN-02).

- React Aria Components provides keyboard behavior, focus handling and roles for menus, dialogs, tables, date fields and forms.
- Color is never the only signal: pass and fail also have text and an icon.
- Submission results are announced through a live region without moving focus.
- The code editor must not trap the keyboard. CodeMirror leaves Tab alone by default for this reason; that default stays.
- The time left in an exam is available as text and isn't announced every second.
- Automated checks: Biome's accessibility lint rules, and axe through Playwright on every page. They find only part of the problems, so each release also gets a manual pass with a keyboard and a screen reader.

### 6.4 Data and forms

- React Router for pages, TanStack Query for server data.
- API types are generated from the backend's OpenAPI document, so a breaking change fails the build.
- While a submission is being graded, the page asks for its status every second or two. That is simple and works through any proxy. Server-sent events are the upgrade path if it proves too slow.
- The live ranking is refreshed the same way, every few seconds. The server computes it from the stored scores and keeps the result briefly in memory, so a full class watching it costs one query. A freeze (RNK-06) is applied on the server, so the hidden results never reach the browser.
- Ranking changes are not announced one by one to screen readers. The participant's own position is available on demand as text.
- Problem descriptions and exam instructions are Markdown, rendered without raw HTML (PRB-03).

## 7. Internationalization

- English and Brazilian Portuguese are both complete at all times. CI compares the keys of the two languages, on the frontend, the backend and the MCP server, and fails when one is missing.
- **Frontend:** i18next. Dates, numbers and plurals use the browser's `Intl` through it, not hand-written formats.
- **Backend:** rust-i18n for e-mails, validation and API messages.
- **Choosing the language:** the user's saved choice, then `Accept-Language`, then English.
- **API errors** look like this. The `code` never changes and `message` is already translated:

```json
{ "code": "exam_closed", "message": "Esta prova já está fechada.", "params": { "closedAt": "2026-12-23T18:00:00Z" } }
```

- Times are stored and sent in UTC and shown in the user's time zone, with the zone visible on exam deadlines.
- Content written by teachers is not translated.

## 8. Dependency policy

1. Exact versions only. In `Cargo.toml` that means `=1.2.3`, because a bare `1.2.3` also accepts newer compatible versions. Both lockfiles are committed, and builds use them frozen.
2. No version published less than **15 days** ago, including indirect dependencies, container images and GitHub Actions:
   - pnpm: `minimumReleaseAge: 21600` (minutes) in `pnpm-workspace.yaml`.
   - Cargo: a CI check reads each crate's publish date from the crates.io index and fails if anything in `Cargo.lock` is too new. Cargo's own setting for this, `registry.global-min-publish-age`, only works from Rust 1.100. Rust 1.99.1 prints a warning and ignores it (tested on 2026-12-24), so don't rely on it.
   - **Rust and Node.js themselves are exempt.** Use the latest patch of Rust 1.99 and Node.js 26.
3. Install scripts are blocked unless a package is explicitly allowed.
4. Container images are pinned by digest. Tags such as `postgres:19.0` are rebuilt often, so a tag alone isn't a fixed version. For official images, the history of `docker-library/repo-info` has the digests that are old enough.
5. No automatic upgrades. Every upgrade is a reviewed change.
6. An urgent security fix may skip the 15 days with the owner's approval and a dated note.
7. `cargo-deny` and `pnpm audit` run in CI. Dependencies must have licenses compatible with GPL-3.0.

## 9. Quality tools

| Area                         | Tool                                                                                                                       |
| ---------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| TypeScript lint and format   | Biome for lint, Prettier for format                                                                                        |
| Rust lint and format         | Clippy with warnings as errors, rustfmt                                                                                    |
| Frontend tests               | Vitest and Testing Library                                                                                                 |
| Backend tests                | cargo-nextest; `#[sqlx::test]` gives each database test its own database                                                   |
| End-to-end and accessibility | Playwright with axe                                                                                                        |
| Sandbox                      | Its own suite: programs that attack the server, the launcher or the compiler, and ordinary programs that must keep working |

## 10. Packaging and releases

### What a release contains

| Artifact                         | Contents                                                                                                                                     |
| -------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Bundle for Linux x64 and ARM64   | `algod-server`, `algod-runner`, the built frontend, `docker-compose.yaml` with its Dockerfiles, example settings, install guide and licenses |
| Server and runner images         | The same programs, for x64 and ARM64                                                                                                         |
| C++ sandbox images               | One to compile, one to run, both with the launcher (section 5). Used by every way of running AlGod                                           |
| Trial image                      | The whole system in one container, including PostgreSQL                                                                                      |
| npm package `@algodplatform/mcp` | The MCP server                                                                                                                               |

There are two compose files, with the same services and settings:

- **In the bundle:** builds the server and runner containers from the programs in the bundle. It downloads only the images AlGod builds on: PostgreSQL, the base image and the C++ sandbox images.
- **As a separate file:** uses the published images. It is the shortest path on Docker Desktop for Windows and macOS.

The programs can also run without Compose, for example as system services with an existing PostgreSQL. The runner still needs Docker for the sandbox.

On Docker Hub, the images are `renatorro/algod-server`, `renatorro/algod-runner`, `renatorro/algod-cpp-compile`, `renatorro/algod-cpp-run` and `renatorro/algod-trial`. GHCR has the same images under the account that owns the GitHub repository.

### Docker Compose: for real exams

- Three services: `server`, `runner` and `database`. Every downloaded image is pinned by digest.
- Only `server` publishes a port. The database is reachable only from the other two.
- Only `runner` gets the Docker socket. With normal Docker that means control of the host, and with rootless Docker, control of the user it runs as. So the runner accepts no connections and does nothing but take jobs from the queue.
- Sandbox containers run next to these services, not inside them. No host folder is shared with them (section 5).

### Trial image: not for real exams

The sandbox needs Docker, and the two usual ways to use Docker from inside a container both weaken the host: its socket gives control of the host, and Docker-in-Docker needs `--privileged`. The trial image uses the socket. That puts the website and Docker access in the same container, which section 2 avoids everywhere else.

- Inside the container, only the runner's user can open the socket. This helps, but it is a weaker barrier than separate containers.
- It warns at startup and shows a notice on every page.
- Its name says what it is: `renatorro/algod-trial`.

### GitHub Actions

| Workflow | Runs on                                                | Does                                                                                            |
| -------- | ------------------------------------------------------ | ----------------------------------------------------------------------------------------------- |
| Checks   | Every pull request and push to `main`                  | Lint, tests, accessibility, translations, API document, dependency age, licenses and advisories |
| Sandbox  | Changes to the runner or its images, and every release | The hostile program suite, on x64 and ARM64                                                     |
| Release  | A tag such as `v2.0.0`                                 | Runs all checks, builds and tests every artifact, then publishes                                |

- Actions are pinned by commit SHA. Each workflow gets only the permissions it needs.
- Every artifact has a SHA-256 checksum, a list of its components (SBOM) and a signed statement of where it was built. Anyone can check that statement with `gh attestation verify`.
- GHCR needs no stored password. Docker Hub has passwordless login for GitHub Actions only for paid organizations and members of its [sponsored open source program](https://docs.docker.com/docker-hub/repos/manage/trusted-content/dsos-program/). So publishing there needs a personal token, which reaches every repository of the owner's account, not only AlGod's. It stays in a protected GitHub environment where each release needs the owner's approval, and it can't delete anything (read and write permission only).
- npm needs no stored password: the workflow uses npm's trusted publishing, which also records where the package was built. The workflow only stages a version, and the owner approves it on npm with two-factor authentication. Set this up right before the first release, because npm discards a new configuration that isn't used within 2 days. The very first version may have to be published by hand.
- After the owner approves a stable release on npm, the package is also listed in the official MCP registry as `io.github.renatorroliveira/algod`. The same name must be in the `mcpName` field of its `package.json`.
- Pull requests never have access to secrets and never publish.

### Versions and branches

- Semantic versioning. The first release is 2.0.0, after versions such as `2.0.0-alpha.1` and `2.0.0-beta.1`. The `latest` image tag only follows stable releases.
- The `gh-pages` branch is reserved for the product's website. Releases don't touch it.

## 11. Versions

The newest stable version that was at least 15 days old on 2026-12-23, except Rust and Node.js, which follow their own rule (section 8). Recheck before the first install.

**Platform**

| Tool                                   | Version | Published     |
| -------------------------------------- | ------- | ------------- |
| Rust                                   | 1.99.1  | 2026-10-15    |
| Node.js 26 LTS (builds and MCP server) | 26.15.1 | 2026-12-17    |
| pnpm                                   | 12.28.0 | 2026-12-07    |
| PostgreSQL                             | 19.0    | 2026-11-19    |
| GCC image                              | 16.2    | pin by digest |

**Frontend**

| Package                                         | Version | Published  |
| ----------------------------------------------- | ------- | ---------- |
| react, react-dom                                | 19.3.1  | 2026-10-14 |
| react-aria-components                           | 1.23.0  | 2026-12-02 |
| react-router                                    | 8.5.3   | 2026-11-24 |
| @tanstack/react-query                           | 5.108.7 | 2026-12-08 |
| i18next                                         | 27.2.11 | 2026-12-04 |
| react-i18next                                   | 18.0.3  | 2026-11-19 |
| codemirror                                      | 6.0.2   | 2025-06-19 |
| @codemirror/lang-cpp                            | 6.0.3   | 2025-06-19 |
| react-markdown                                  | 10.1.0  | 2025-03-07 |
| openapi-fetch                                   | 0.17.0  | 2026-02-11 |
| openapi-typescript                              | 7.13.0  | 2026-02-11 |
| tailwindcss, @tailwindcss/vite                  | 4.3.5   | 2026-11-06 |
| typescript                                      | 7.0.2   | 2026-07-08 |
| vite                                            | 8.4.2   | 2026-12-08 |
| @vitejs/plugin-react                            | 6.3.1   | 2026-12-02 |
| @biomejs/biome                                  | 2.6.10  | 2026-12-03 |
| prettier                                        | 3.10.2  | 2026-12-03 |
| vitest                                          | 5.1.2   | 2026-11-25 |
| @testing-library/react                          | 16.3.3  | 2026-08-27 |
| @playwright/test                                | 1.65.2  | 2026-12-01 |
| @axe-core/playwright                            | 4.14.1  | 2026-11-24 |
| @fontsource-variable/atkinson-hyperlegible-next | 5.3.1   | 2026-12-06 |
| @fontsource-variable/intel-one-mono             | 5.3.1   | 2026-12-06 |

**MCP server**

| Package                              | Version | Published  |
| ------------------------------------ | ------- | ---------- |
| @modelcontextprotocol/server         | 2.5.0   | 2026-12-08 |
| @modelcontextprotocol/client (tests) | 2.5.0   | 2026-12-08 |
| zod                                  | 4.6.7   | 2026-10-12 |

It also uses openapi-fetch and i18next, listed above.

**Backend**

| Crate                     | Version | Published  | Use                                |
| ------------------------- | ------- | ---------- | ---------------------------------- |
| tokio                     | 1.54.1  | 2026-10-21 | Async runtime                      |
| axum                      | 0.8.9   | 2026-04-14 | Web framework                      |
| axum-server               | 0.9.2   | 2026-11-11 | TLS and HTTP/2                     |
| rustls                    | 0.23.48 | 2026-12-03 | TLS                                |
| tower                     | 0.5.3   | 2026-01-12 | Middleware                         |
| tower-http                | 0.7.1   | 2026-08-31 | Static files, gzip, CSRF, limits   |
| tower_governor            | 0.8.0   | 2025-08-14 | Rate limits                        |
| sqlx                      | 0.9.1   | 2026-11-18 | Database and migrations            |
| tower-sessions            | 0.15.0  | 2026-02-01 | Sessions                           |
| tower-sessions-sqlx-store | 0.16.0  | 2026-11-11 | Sessions in PostgreSQL             |
| argon2                    | 0.6.0   | 2026-08-27 | Password hashing                   |
| bollard                   | 0.22.0  | 2026-11-30 | Docker API, runner only            |
| serde                     | 1.0.230 | 2026-12-08 | Serialization                      |
| serde_json                | 1.0.157 | 2026-12-07 | JSON                               |
| validator                 | 0.21.0  | 2026-07-27 | Input validation                   |
| utoipa                    | 6.0.0   | 2026-09-22 | OpenAPI                            |
| utoipa-axum               | 0.3.0   | 2026-09-22 | OpenAPI for Axum routes            |
| rust-i18n                 | 4.2.4   | 2026-09-29 | Translations                       |
| lettre                    | 0.11.25 | 2026-12-02 | E-mail                             |
| csv                       | 1.4.0   | 2025-10-17 | Report export                      |
| bytes                     | 1.12.2  | 2026-11-17 | Buffers, runner only               |
| futures-util              | 0.3.34  | 2026-08-11 | Streams from Docker, runner only   |
| libc                      | 0.2.191 | 2026-10-16 | System calls, launcher only        |
| tracing                   | 0.1.44  | 2025-12-18 | Logging                            |
| tracing-subscriber        | 0.3.23  | 2026-03-13 | Log output                         |
| thiserror                 | 2.0.21  | 2026-09-23 | Error types                        |
| anyhow                    | 1.0.105 | 2026-11-23 | Startup errors                     |
| config                    | 0.15.27 | 2026-09-30 | Settings from file and environment |
| clap                      | 4.6.10  | 2026-11-24 | Command line                       |
| uuid                      | 1.29.3  | 2026-11-17 | Identifiers                        |
| time                      | 0.3.55  | 2026-08-01 | Dates                              |
| cargo-nextest (tool)      | 0.9.152 | 2026-11-13 | Test runner                        |
| cargo-deny (tool)         | 0.22.3  | 2026-12-03 | License and advisory checks        |

Cargo resolves the crates above together with no conflicts, and all of them support Rust 1.99. Only the ones the sandbox prototype uses have been compiled, and the frontend set hasn't been installed.

## 12. Not used, and why

| Option                      | Reason                                                                                                                                                                                           |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| MongoDB                     | Section 3                                                                                                                                                                                        |
| Smithy                      | Section 4                                                                                                                                                                                        |
| Redis or a message broker   | PostgreSQL covers the queue. One less service to host                                                                                                                                            |
| Next.js or server rendering | Needs Node in production. The pages are behind a sign-in, so search engines don't matter                                                                                                         |
| JWT                         | Can't be revoked at once                                                                                                                                                                         |
| Judge0 as the sandbox       | A second platform to host and secure. Its design and failures are still our best reference                                                                                                       |
| Docker-in-Docker            | Needs `--privileged`, even in its rootless version                                                                                                                                               |
| gVisor                      | Doesn't work with rootless Docker, was slower, and failed limits that normal Docker applies. The price is one layer less against unknown kernel flaws. It can come back as an option after 2.0.0 |
| HTTP/3                      | Little gain for this kind of site. A reverse proxy can add it later                                                                                                                              |
| testcontainers              | Its newest version old enough for the policy conflicts with bollard 0.22, and `#[sqlx::test]` covers the need                                                                                    |

## 13. To prove before building on it

| ID  | Question                                                                                  | Done when                                                                                                           |
| --- | ----------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| S-4 | Is CodeMirror usable with NVDA, VoiceOver and Orca?                                       | A test with each one. If not, offer a plain text area as an alternative                                             |
| S-5 | Does the compose file work the same on Linux and on Docker Desktop for Windows and macOS? | A full exam runs on each one, and the limits of S-3 still hold                                                      |
| S-6 | Do the bundled programs run on any current Linux distribution?                            | Fully static builds start on Debian, Fedora and Alpine, for x64 and ARM64                                           |
| S-7 | Do assistants stay within their limits when submitted code tells them not to?             | A set of hostile submissions, tried with several assistants, causes no forbidden change and reveals no hidden field |

**Answered by the sandbox prototype** on 2026-12-24, on Linux x64. ARM64 is still untested, and S-5 covers Docker Desktop.

| ID  | Question                                           | Answer                                                                                                                                     |
| --- | -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| S-1 | Does the sandbox hold?                             | Yes. All 74 tests pass on normal and rootless Docker. gVisor failed 6 or 7 of them and was left out                                        |
| S-2 | Is a new container per case fast enough?           | No, so each submission gets one container for all its cases. A class of 60 then takes 12 s on a desktop and 18 s on a VM with 8 processors |
| S-3 | Do all resource limits work under rootless Docker? | Yes, with systemd. Without it, the runner refuses to start                                                                                 |

## 14. Sources

- [Sandbox prototype: report](https://github.com/renatorroliveira/algod/blob/feat/sandbox-prototype/prototypes/sandbox/REPORT.md)
- [Docker: daemon attack surface](https://docs.docker.com/engine/security/)
- [gVisor documentation](https://gvisor.dev/docs/)
- [Docker: rootless tips, Docker-in-Docker](https://docs.docker.com/engine/security/rootless/tips/)
- [Smithy to OpenAPI](https://smithy.io/2.0/guides/model-translations/converting-to-openapi.html), [smithy-rs](https://github.com/smithy-lang/smithy-rs) and [smithy-typescript](https://github.com/smithy-lang/smithy-typescript)
- [GitHub: artifact attestations](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations) and [Docker: OIDC for GitHub Actions](https://www.docker.com/blog/docker-oidc-connections-for-github-actions-available-for-docker-orgs/)
- Judge0 advisories: [CVE-2024-28185](https://nvd.nist.gov/vuln/detail/CVE-2024-28185), [CVE-2024-28189](https://nvd.nist.gov/vuln/detail/CVE-2024-28189), [CVE-2024-29021](https://nvd.nist.gov/vuln/detail/CVE-2024-29021)
- [PostgreSQL: SKIP LOCKED](https://www.postgresql.org/docs/current/sql-select.html)
- [MongoDB: transactions](https://www.mongodb.com/docs/manual/core/transactions/) and [SSPL FAQ](https://www.mongodb.com/legal/licensing/server-side-public-license/faq)
- [tower-http: csrf](https://docs.rs/tower-http/0.7.1/tower_http/csrf/index.html) and [ServeDir](https://docs.rs/tower-http/0.7.1/tower_http/services/struct.ServeDir.html)
- [CodeMirror: Tab handling](https://codemirror.net/examples/tab/)
- [pnpm: minimumReleaseAge](https://pnpm.io/settings/dependency-resolution) and [Cargo: configuration](https://doc.rust-lang.org/stable/cargo/reference/config.html)
- [MCP: authorization](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization), [TypeScript SDK v2](https://ts.sdk.modelcontextprotocol.io/v2/) and [registry](https://modelcontextprotocol.io/registry/quickstart)
- [RFC 8252: OAuth for native apps](https://www.rfc-editor.org/rfc/rfc8252) and [npm: trusted publishing](https://docs.npmjs.com/trusted-publishers)
- [WCAG 2.2](https://www.w3.org/TR/WCAG22/)
