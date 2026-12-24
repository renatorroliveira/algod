# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Scope

This branch, `v1-legacy`, is the legacy v1 of AlGod and is a **frozen reference**. Read it to understand how v1 behaves; do not modernize, refactor or fix it unless explicitly asked. v2 is a rewrite on `main`, which has an unrelated history, and nothing here applies to it.

AlGod is a Portuguese-language web app for programming exams, built for UFLA. Teachers assemble exams from problems, students solve them in C++, and an external program grades them. This repo is only the web module.

## Commands

There are none: no build, lint, formatter, dependency manifest or automated tests.

- `Test*.php` files are the exam entity ("prova"), not unit tests.
- `application/PHPMailer/` is vendored (5.1). Its `test/` folder is the library's own suite.

Nothing in the repo documents how to run the app. From the code, it needs:

- **PHP 5.3 to 5.6 with `ext/mysql`.** `mysql_*` was removed in PHP 7.0, and `new DAO(User)` passes a bare class name as an undefined constant, which is fatal in PHP 8.
- **HTTPS served by PHP's own web server.** `application/static/header.php:2` redirects unless `$_SERVER["HTTPS"]` is `"on"`, so `php -S` or a TLS-terminating proxy without that variable will loop.
- **A MySQL schema that is not in the repo.** Table and column names have to be recovered from the constructors in `application/model/`. `GROUP BY` combined with `SELECT *` probably also requires `ONLY_FULL_GROUP_BY` to be off.
- **An `algoddecrypter` binary on the web server's PATH**, plus one grader binary per exam at `application/correctors/algod<tst_id>`. Neither the binaries nor their source are here.

Configuration is hardcoded, with no environment variables: the database in `application/conf/config_db.php`, SMTP in `application/controller/UserBS.php`. Both contain committed credentials. Never copy the values into output, docs or new code.

## Architecture

Plain PHP with no framework, router or autoloader. Each URL is a file.

- **Pages** (`application/*.php`) set guard variables, include `static/header.php`, render a widget from `view/`, then include `static/footer.php`.
- **Forms** POST to `controller/XController.php`, which switches on `$_POST['_action']`, calls `XBS` and redirects.
- **`controller/XBS.php`** holds the business logic and the permission checks that actually work. Views also call these classes directly to read data.
- **`model/`** is a small hand-written ORM:
  - Each `Model` subclass declares its table, columns, keys and foreign models in its constructor.
  - `QueryBuilder` builds SELECTs and `DAO` builds INSERT and UPDATE strings.
  - Columns have a per-table prefix (`usr_`, `dsc_`, `prb_`, `evc_`, `tst_`, `tpb_`, `ttl_`, `tsl_`). Joins are `SELECT DISTINCT *`, and `Model::setFields` fills the nested models from that one flat row.

Because of the flat row, a nested model can hold the wrong record. In a trial query, every `usr_*` value is the student's, including under `test -> discipline -> user`.

Data model: a user owns disciplines, a discipline has problems and tests, and a problem has evaluation cases (inputs, outputs and C++ types as `&`-separated strings). `testproblems` links problems to a test with a question number and weight. `testtrial` has one row per user, test and problem, overwritten on each attempt.

Access levels (`usr_accessLevel`): 1 is the default at registration, 3 and up manages problems and tests, 5 and up manages their own disciplines, 6 and up manages anyone's.

### Exam and grading flow

This spans several files and an external program:

1. `problemBundleInit.php` exports an exam's problems and evaluation cases as a C++ fragment, to be compiled into that exam's grader.
2. The student enters the exam password. `encodePassword.php` hashes it with SHA-1 and passes the hash in the URL to `testTrials.php`.
3. `view/TestTryView.php` checks the hash and the open window, creates one empty trial per problem, and links to the grader download.
4. The student runs the grader locally. It prints an encrypted code, which they submit with their source. The server never compiles or runs the source.
5. `TestTrialBS::save` runs `algoddecrypter` on the code and expects exit status 0 and `matricula<TAB>host<TAB>question<TAB>score`.
6. If the student ID (matrícula) and question number match, it stores `score * tst_scoreAttenuationPerTrial ^ previous trials`.

## Reading and editing files

- **Files with accented text are ISO-8859-1, not UTF-8**, matching the `latin1` DB connection. Read them with `iconv -f latin1 -t utf-8 <file>`. Editors that assume UTF-8 will corrupt them, so if an edit is requested, convert back and check the diff.
- Five files contain CRLF: `application/index.php`, `static/header.php`, `static/footer.php`, `model/Database.php` and `conf/config_db.php`.
- Includes resolve from the entry script's working directory, hence the paired `@include "./model/X.php"` and `@include "../model/X.php"`. One of each pair always fails, and `@` also hides files that are really missing.
- Deletes are soft (`*_deleted = 1`). `findNotDeleted` filters them out; `findAll` does not.
- `DAO::update` skips null values, so it cannot set a column to NULL.
- Dates are `d/m/Y H:i:s` in the UI and `Y-m-d H:i:s` in SQL. Convert with the helpers in `Model`.

## Known defects

Do not treat these as intended behavior or carry them into other code.

### Security

- **Page guards do not work.** `application/static/header.php:16` checks `$__REQUIRED_ACCESS_LEVEL__`, but every guarded page except `profile.php` sets `$__REQUIRE_ACCESS_LEVEL__`. Most `findNotDeleted` methods have no check either, so `testReport.php` (grades), `evaluationCases.php` (expected answers) and `testProblems.php` can be read without logging in.
- **Command injection:** `ttl_code` goes unescaped into `exec()` at `application/controller/TestTrialBS.php:68`.
- **SQL injection:** `DAO` and `QueryBuilder` concatenate raw values (`application/model/DAO.php:36`, `application/model/DAO.php:59`, `application/model/QueryBuilder.php:176`). Only `ttl_sourcefile` is escaped.
- **XSS:** no output is HTML-escaped anywhere.
- **Weak hashing:** passwords are unsalted SHA-1.
- **Exam limits are only enforced in the UI.** `TestTrialBS::save` does not check the maximum trials, the open window or the exam password.

### Logic

- A rejected code sets the stored score to 0, wiping an earlier valid score, but does not count as a trial (`application/controller/TestTrialBS.php:75`).
- Saving an existing test always re-hashes the password field, so leaving it blank changes the password to the hash of an empty string (`application/controller/TestBS.php:73`).
- `TestTrialBS::delete` does nothing, because `ttl_deleted` is not a declared field of the model.
- `EvaluationCaseBS` sorts its unfiltered lists by `discipline.prb_title` without joining that table. The query fails and the list looks empty (`application/controller/EvaluationCaseBS.php:92`).
- "Minhas Provas" averages scores without weights, unlike the weighted report (`application/view/UserTestsList.php`).

Dead code: `view/CorrectorField.php`, `controller/UserBS.php.bak`, `Database::autenticar`, `DAO::retrieveByExample`.
