# AlGod v2: Business Requirements Document

| Field        | Value                            |
| ------------ | -------------------------------- |
| Status       | Draft v0.6                       |
| Owner        | Renato Oliveira                  |
| Last updated | 2026-12-25                       |
| Based on     | AlGod v1.5.0, branch `v1-legacy` |
| Related      | [TECH-STACK.md](TECH-STACK.md)   |

## 1. Summary

AlGod runs programming exams and competitions. Teachers write problems with evaluation cases and combine them into exams. Students open an exam with a password and submit code. The system grades it and produces reports.

v2 keeps the features of v1 with one major change: **submitted code is compiled and run on the server, in a sandbox.** It also adds a live ranking for competitions and an official way for teachers to use AI assistants. Smaller differences, such as fixes and owner decisions, are marked in each requirement. In v1, students downloaded a grader program, ran it on their own computer, and pasted the code it printed into the website. The server never saw the program run.

The product is self-hosted by professors, universities, schools and learning platforms that want HackerRank-style exams without paying for a commercial platform.

## 2. What the change means

**Goes away**, because it only existed to support grading on the student's computer:

- the grader download, and the hand-built grader program for each exam
- the export of problems as a C++ file
- the printed result code and its decryption
- matching the student ID and question number inside that code
- recording the student's computer name

**Becomes possible:**

- Students need only a browser.
- A grade comes from a run the server controls, so it can't be forged on the student's machine.
- A problem fixed after the exam starts doesn't need a new grader to be distributed.

**Becomes our responsibility:** running untrusted code safely, having enough capacity when a whole class submits at once, and telling students clearly what happened to each submission.

## 3. How to read the requirements

Each requirement has a stable ID and an origin:

| Origin       | Meaning                                                                                               |
| ------------ | ----------------------------------------------------------------------------------------------------- |
| **v1**       | v1 works this way                                                                                     |
| **v1 fix**   | v1 intended this, but the feature was missing, broken or unsafe                                       |
| **Sandbox**  | Follows directly from grading on the server                                                           |
| **Owner**    | Decided by the owner                                                                                  |
| **Proposed** | Fills a gap v1 leaves open. **Not approved: the owner must confirm or change it**. None at the moment |

## 4. Roles

Each role includes the permissions of the ones above it. v1 stored only a number; the names are new.

| Role          | v1 level | Can do                                                                                                                         |
| ------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------ |
| Visitor       | none     | Register, sign in, recover a password                                                                                          |
| Student       | 1        | Take exams, see own results, edit own profile                                                                                  |
| Teacher       | 3        | Manage problems, evaluation cases and exams in the disciplines they are invited to (DIS-05), and see reports and logs (DIS-06) |
| Coordinator   | 5        | Create disciplines, manage their own and invite teachers to them                                                               |
| Administrator | 6        | Manage every discipline; manage users (ACC-07)                                                                                 |

## 5. Glossary

| Term            | v1 term (pt-BR) | Meaning                                                               |
| --------------- | --------------- | --------------------------------------------------------------------- |
| Discipline      | Disciplina      | A course or subject that groups problems and exams                    |
| Problem         | Problema        | A programming task                                                    |
| Evaluation case | Caso de teste   | Inputs for a problem and the outputs a correct program produces       |
| Sample case     | none            | An evaluation case whose inputs and expected outputs students may see |
| Exam            | Prova           | A timed set of problems. v1's code calls it "Test"                    |
| Question        | Questão         | A problem attached to an exam, with a number and a weight             |
| Attempt         | Tentativa       | A submission that counts toward the question's limit                  |
| Attenuation     | Atenuação       | Factor that lowers the value of each further attempt                  |
| Student ID      | Matrícula       | The institution's registration number for the student                 |

## 6. Requirements

### 6.1 Accounts

| ID     | Requirement                                                                                                                                               | Origin |
| ------ | --------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| ACC-01 | Anyone can register with full name, e-mail, student ID and password, all required. New accounts are students.                                             | v1     |
| ACC-02 | Users sign in with e-mail and password. A failed sign-in doesn't say which one was wrong.                                                                 | v1     |
| ACC-03 | E-mail and student ID are unique in an installation.                                                                                                      | Owner  |
| ACC-04 | Password recovery sends a single-use link that expires. The current password keeps working until the link is used.                                        | v1 fix |
| ACC-05 | Users edit their own profile. They can't raise their own role.                                                                                            | v1     |
| ACC-06 | Nobody can create or promote an account above their own role. v1 checked this only when creating accounts and when users edited themselves.               | v1 fix |
| ACC-07 | Administrators can list users and change their role. v1 had the rule but no screen.                                                                       | Owner  |
| ACC-08 | Installing AlGod includes a step that creates the first administrator.                                                                                    | Owner  |
| ACC-09 | The server checks the role on every page's data and on every action.                                                                                      | v1 fix |
| ACC-10 | Saving the profile requires the current password, which protects an account left open on a shared computer. A new password is a separate, optional field. | Owner  |

### 6.2 Disciplines

| ID     | Requirement                                                                                                                                                                                        | Origin |
| ------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| DIS-01 | Coordinators create disciplines with a name and a code, and edit or delete the ones they own.                                                                                                      | v1     |
| DIS-02 | Administrators edit or delete any discipline. Editing one doesn't change its owner.                                                                                                                | v1 fix |
| DIS-03 | There is no enrollment: signed-in users see the visible exams of every discipline.                                                                                                                 | v1     |
| DIS-04 | Deleting anything in the system hides it and keeps the data.                                                                                                                                       | v1     |
| DIS-05 | A discipline's owner invites teachers to it and can remove them. Only the owner, the invited teachers and administrators manage its problems and exams. In v1, any teacher could edit all of them. | Owner  |
| DIS-06 | The same people, and no other teachers, see the reports and logs of its exams. In v1, any teacher could.                                                                                           | Owner  |

### 6.3 Problems and evaluation cases

| ID     | Requirement                                                                                                                                                                                                                                                                                                                          | Origin |
| ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------ |
| PRB-01 | Teachers create, edit and delete problems: title, description, difficulty (a whole number) and discipline, all required.                                                                                                                                                                                                             | v1     |
| PRB-02 | The problem list filters by discipline and title together, shows the number of evaluation cases, and flags zero.                                                                                                                                                                                                                     | v1 fix |
| PRB-03 | Problem descriptions and exam instructions support formatting and can be previewed. They can never run scripts in a reader's browser.                                                                                                                                                                                                | v1 fix |
| PRB-04 | A problem has evaluation cases. Each is a list of inputs and a list of expected outputs, and each value has a data type.                                                                                                                                                                                                             | v1     |
| PRB-05 | Values are entered one by one, so any character is allowed and every value has a type.                                                                                                                                                                                                                                               | v1 fix |
| PRB-06 | Only problems with at least one evaluation case can be added to an exam, and the last case of a problem that is in an exam can't be deleted. v1 silently left problems without cases out of the grader.                                                                                                                              | Owner  |
| PRB-07 | Each evaluation case has a weight above 0, so harder cases can count more (SUB-08).                                                                                                                                                                                                                                                  | Owner  |
| PRB-08 | The teacher can mark cases as samples (SUB-13).                                                                                                                                                                                                                                                                                      | Owner  |
| PRB-09 | Outputs are compared by data type: decimals match within 0.000001, absolute or relative, which the teacher can change for a problem, whole numbers and text must match, and extra spaces and blank lines are ignored. The teacher can switch a problem to exact text, which ignores only spaces at line ends and a final blank line. | Owner  |
| PRB-10 | Teachers can run their own solution against a problem's cases in the same sandbox and see the full result of each case.                                                                                                                                                                                                              | Owner  |

### 6.4 Exams

| ID     | Requirement                                                                                                                                                                                                                 | Origin |
| ------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| EXM-01 | Teachers create, edit and delete exams: title, instructions, password, visible period, open period, attempts per question, attenuation, activity log on or off, discipline.                                                 | v1     |
| EXM-02 | Each period must start before it ends, and the open period must fall inside the visible one.                                                                                                                                | Owner  |
| EXM-03 | Teachers add problems to an exam with a question number and a weight, change both, and remove problems. A problem appears once per exam.                                                                                    | v1     |
| EXM-04 | During the visible period, signed-in users see the exam's discipline, title, dates and instructions, even before it opens or after it closes.                                                                               | v1     |
| EXM-05 | Opening an exam needs its password. Leaving the password blank while editing keeps the current one.                                                                                                                         | v1 fix |
| EXM-06 | The server enforces the open period, the password and the attempt limit when the exam is opened and on every submission.                                                                                                    | v1 fix |
| EXM-07 | The exam page shows the closing time, attempt limit, attenuation, the maximum score of each attempt, the instructions, and the questions in order.                                                                          | v1     |
| EXM-08 | Each question shows its number, title, weight, description, attempts used and current score, plus the latest submission's result, time, IP address and code.                                                                | v1     |
| EXM-09 | A student who tries to open an exam outside its open period doesn't enter its report.                                                                                                                                       | v1 fix |
| EXM-10 | After an exam closes, it appears in the student's "My exams" with the final grade, the score of each question and the submitted code.                                                                                       | v1     |
| EXM-11 | Each exam has its own settings for compile errors (SUB-09) and feedback (SUB-13), and the installation sets their defaults. The ranking (6.9) is also set per exam, and is always off until the exam's teachers turn it on. | Owner  |
| EXM-12 | A new exam is a draft that students never see, whatever its dates. A teacher publishes it on the website, after a summary of all its settings.                                                                              | Owner  |

### 6.5 Submission and grading

| ID     | Requirement                                                                                                                                                                                                                                                                                                                                                         | Origin  |
| ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------- |
| SUB-01 | Students submit C++ source code on the exam page. They download, install and run nothing.                                                                                                                                                                                                                                                                           | Sandbox |
| SUB-02 | The server compiles the code and runs it against every evaluation case of the problem, in a sandbox.                                                                                                                                                                                                                                                                | Sandbox |
| SUB-03 | Submitted code can't reach the network, the server, other submissions or the expected outputs, and can't slow down the website.                                                                                                                                                                                                                                     | Sandbox |
| SUB-04 | Compile time, run time, memory, output size, source size and the size of the compiled program are limited. The installation sets the limits.                                                                                                                                                                                                                        | Sandbox |
| SUB-05 | Students see the progress of a submission and its result without reloading the page.                                                                                                                                                                                                                                                                                | Sandbox |
| SUB-06 | Every submission is kept, with its source, result, time and IP address, until it is anonymized (GEN-06). v1 kept the latest one, and earlier ones only in the optional log. SCO-02 needs them all.                                                                                                                                                                  | Owner   |
| SUB-07 | Programs read the inputs from standard input and write the answers to standard output.                                                                                                                                                                                                                                                                              | Owner   |
| SUB-08 | The grade of a submission is 100 × the weight of the passed cases ÷ the weight of all cases. For example, with weights 1, 1 and 3, passing only the first and last cases gives 80.                                                                                                                                                                                  | Owner   |
| SUB-09 | Code that doesn't compile shows the compiler's message. A compiled program over the size limit is treated the same way, with a message that says so. By default neither uses an attempt; each exam can change that.                                                                                                                                                 | Owner   |
| SUB-10 | Wrong answers, crashes and exceeded limits use an attempt, including the time and memory limits while compiling. The size of the compiled program is the exception (SUB-09). A crash is when a signal ends the program, for example after an invalid memory access or an uncaught exception. A right answer counts even if the program returns a code other than 0. | Owner   |
| SUB-11 | A failure of the platform never costs the student an attempt. The submission stays in the queue and is graded again.                                                                                                                                                                                                                                                | Owner   |
| SUB-12 | A submission received before closing time counts, even if grading finishes later.                                                                                                                                                                                                                                                                                   | Owner   |
| SUB-13 | Each exam sets what students see after a submission: **grade only** (default), the **result of each case** (passed, wrong answer, crash, time or memory), or the **result of each case plus the inputs and expected outputs of the samples**.                                                                                                                       | Owner   |
| SUB-14 | A student has at most one submission waiting per question. It reserves an attempt when it arrives and keeps it while the platform retries. The attempt is given back only if the code doesn't compile or the program is too large, and the exam doesn't count that (SUB-09), or if the platform finally gives up on grading it.                                     | Owner   |

### 6.6 Scoring

| ID     | Requirement                                                                                                                               | Origin |
| ------ | ----------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| SCO-01 | Attempt score = grade × attenuation ^ number of earlier attempts. With attenuation 0.5, attempts are worth at most 100, 50, 25 and so on. | v1     |
| SCO-02 | The installation chooses how attempts become the question's score: **best** (default), **last** or **average**. v1 always used the last.  | Owner  |
| SCO-03 | Average is the mean of the attempt scores after attenuation.                                                                              | Owner  |
| SCO-04 | An exam keeps the setting that was active when it first opened, so changing it never alters past grades.                                  | Owner  |
| SCO-05 | Final grade = 100 × Σ(question score × weight) ÷ Σ(100 × weight). A question with no attempt scores 0.                                    | v1     |
| SCO-06 | Students and teachers see the same final grade. v1 showed students an average that ignored weights.                                       | v1 fix |

Example with attenuation 0.5 and three attempts graded 60, 100 and 40:

| Attempt | Grade | Attempt score |
| ------- | ----- | ------------- |
| 1       | 60    | 60            |
| 2       | 100   | 50            |
| 3       | 40    | 10            |

The question scores **60** with best, **10** with last and **40** with average.

Final grade example: two questions score 100 and 50, with weights 2 and 3. The accumulated score is 350 of 500, so the final grade is 70.

### 6.7 Reports

| ID     | Requirement                                                                                                                                                       | Origin |
| ------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| REP-01 | Each exam has a report with the number of questions, maximum accumulated score, number of students, and class averages of the accumulated score and final grade.  | v1     |
| REP-02 | For each student it shows student ID, name, accumulated score, final grade, questions delivered and delivery grade (100 × delivered ÷ questions), sorted by name. | v1     |
| REP-03 | A question counts as delivered when it has at least one attempt. v1 checked whether the source was longer than 50 characters.                                     | Owner  |
| REP-04 | Students who opened the exam and submitted nothing appear with 0 and count in the averages. Students who never opened it don't appear.                            | v1     |
| REP-05 | The report exports to CSV with the same data and opens correctly in common spreadsheet programs, including accents and commas.                                    | v1 fix |
| REP-06 | Teachers can open the code and result of every submission from the report. v1 showed them only in the activity log, when it was on.                               | Owner  |

### 6.8 Activity log

| ID     | Requirement                                                                                                                       | Origin |
| ------ | --------------------------------------------------------------------------------------------------------------------------------- | ------ |
| LOG-01 | When the log is on for an exam, the system records each time a student opens it and each submission.                              | v1     |
| LOG-02 | Teachers see the log grouped by student, newest first: time, IP address, question, score, message and, for submissions, the code. | v1     |

### 6.9 Live ranking

v1 had no ranking. It makes AlGod usable for competitions.

| ID     | Requirement                                                                                                                                                                                                                                                                           | Origin |
| ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| RNK-01 | An exam can show a live ranking of its participants. It updates without reloading the page.                                                                                                                                                                                           | Owner  |
| RNK-02 | The exam's teachers choose who sees it: **off** (default), **nicknames** or **real names**. With nicknames, each participant picks one for that exam. Teachers always see real names.                                                                                                 | Owner  |
| RNK-03 | By default, the ranking orders by final grade. Ties go to whoever reached their current grade first, by the time the submission arrived, not the time it was graded.                                                                                                                  | Owner  |
| RNK-04 | An exam can use ICPC order instead: most problems solved, then least total time, with 20 minutes added for each wrong attempt. This order doesn't change grades.                                                                                                                      | Owner  |
| RNK-05 | In ICPC order, a problem is solved when a submission passes every case. Time counts from the start of the open period, and wrong attempts add time only on problems that end up solved.                                                                                               | Owner  |
| RNK-06 | An exam can freeze the ranking for its last minutes. It is off by default. While frozen, participants see the ranking as it was plus their own results, and teachers see it live. The final result appears after the exam closes and every submission that arrived on time is graded. | Owner  |

### 6.10 Whole product

| ID     | Requirement                                                                                                                                                                                                                                                                                                                            | Origin |
| ------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| GEN-01 | Every screen, message and e-mail is available in English and Brazilian Portuguese. Users can switch, and more languages can be added later.                                                                                                                                                                                            | Owner  |
| GEN-02 | Every page meets WCAG 2.2 level AA, including the code editor and live results.                                                                                                                                                                                                                                                        | Owner  |
| GEN-03 | An institution can host the product on its own server, with no paid service. Only password recovery needs an outside system: an e-mail server.                                                                                                                                                                                         | Owner  |
| GEN-04 | The website and its API share one address, and browsers can use the API only from that address. The only other official client is the MCP server (6.12).                                                                                                                                                                               | Owner  |
| GEN-05 | No v1 data is migrated. v1 isn't running anywhere, as far as the owner knows.                                                                                                                                                                                                                                                          | Owner  |
| GEN-06 | Personal data is anonymized automatically after a period the installation sets, 2 years by default. Administrators can also do it earlier, on request.                                                                                                                                                                                 | Owner  |
| GEN-07 | The period counts from the day an exam closes for its submissions and logs, and from the last sign-in for accounts. Anonymizing removes the name, nickname, e-mail, student ID and IP addresses, and the submitted code with its compiler messages, program output and copies in the log. Grades stay, so class averages don't change. | Owner  |

### 6.11 Installation and releases

| ID     | Requirement                                                                                                                                                                  | Origin |
| ------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| REL-01 | Each release has a bundle to download for Linux on x64 and ARM64. Its `docker-compose.yaml` starts the whole system from the programs in the bundle.                         | Owner  |
| REL-02 | The system also runs with Docker Desktop on Windows and macOS.                                                                                                               | Owner  |
| REL-03 | Container images are published on Docker Hub and GitHub's registry (GHCR).                                                                                                   | Owner  |
| REL-04 | A single image contains the whole system, for trying AlGod out. It is clearly labeled as unfit for real exams, because a flaw in its website could give control of the host. | Owner  |
| REL-05 | GitHub Actions builds, tests, packages and publishes every release. The owner approves each one before it becomes public.                                                    | Owner  |
| REL-06 | The first public release is 2.0.0, after alpha and beta versions.                                                                                                            | Owner  |
| REL-07 | npm packages are published under `@algodplatform`, and Docker Hub images under the owner's account, as `renatorro/algod-*`. The product itself is called AlGod.              | Owner  |

### 6.12 AI assistants (MCP)

MCP, the Model Context Protocol, is the open standard that lets AI assistants use other systems. v1 had nothing like it.

| ID     | Requirement                                                                                                                                                                                                                                                                                                                                            | Origin |
| ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------ |
| MCP-01 | AlGod has an official MCP server, so a teacher's AI assistant can work with AlGod on the teacher's behalf. It is an npm package that runs on the teacher's computer and connects to their installation.                                                                                                                                                | Owner  |
| MCP-02 | Only teachers, coordinators and administrators can connect an assistant. Students can't, so an assistant can't use it to read questions or submit answers.                                                                                                                                                                                             | Owner  |
| MCP-03 | To connect, the teacher signs in to AlGod in the browser and approves the assistant. The assistant never sees the password.                                                                                                                                                                                                                            | Owner  |
| MCP-04 | Within the teacher's own permissions (DIS-05, DIS-06), an assistant can read problems, evaluation cases, exams and reports, create and edit problems and cases, run solutions in the sandbox (PRB-10), and prepare draft exams (EXM-12). It can do nothing else.                                                                                       | Owner  |
| MCP-05 | An assistant can't publish an exam or change a published one, even after it closes. It also can't change any problem or case that a published exam uses. It can't delete anything, remove cases or questions, change grades, users or settings, or invite teachers. The server enforces this.                                                          | Owner  |
| MCP-06 | For student data, an assistant gets grades, results and submitted code with the **student ID**, so grades can be matched with the institution's own systems. The server never sends it the name, nickname, e-mail or IP address fields. Code, compiler messages and program output are sent as they are, so they can contain a name the student typed. | Owner  |
| MCP-07 | The approval page asks for the password again, even if the teacher is signed in. It says what the assistant can do and which data it receives, including student IDs and code, and that the data may go to an outside AI company.                                                                                                                      | Owner  |
| MCP-08 | Teachers see their connected assistants in their profile and can disconnect them. A connection also ends after 30 days without use, after 1 year in any case, when the password is changed or recovered, and when the account loses the teacher role, is deleted or is anonymized.                                                                     | Owner  |
| MCP-09 | Administrators can disconnect any assistant and turn the feature off for the whole installation.                                                                                                                                                                                                                                                       | Owner  |
| MCP-10 | The package ships with 2.0.0.                                                                                                                                                                                                                                                                                                                          | Owner  |
| MCP-11 | When an assistant changes a problem or a case, the earlier version is kept and the teacher can restore it.                                                                                                                                                                                                                                             | Owner  |

## 7. Out of scope

Not planned for the first release:

- programming languages other than C++
- enrollment in disciplines or classes
- plagiarism detection
- integration with learning platforms such as Moodle
- connecting assistants that run only on the web, which would need an MCP address on each installation

## 8. Open decisions

The questions of earlier drafts (OD-1 to OD-9) were decided on 2026-12-24 and are now requirements. New ones go here, starting at OD-12.

| ID    | Question                                                                                                                                                                                                                                                              | Proposal                                                                                                                                                                                                         |
| ----- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| OD-10 | SUB-03 says submitted code can't slow down the website. The sandbox prototype showed that one machine can't promise that: beside programs that never stop, another container took 1% to 64% longer at the median of each measurement, and up to 90% in the worst run. | **Proposed:** SUB-03 asks for a maximum response time under attack instead, measured once the website exists. Installations that need more run the sandbox on a separate machine.                                |
| OD-11 | SUB-11 says a failure of the platform never costs an attempt. But on an overloaded server, code can reach a limit in real time or run out of memory without being at fault, and the runner can't always tell the difference.                                          | **Proposed:** the runner tries once more in each of these cases, and then it counts. This is a small exception to SUB-11. Without it, hostile code could cause these cases on purpose and never lose an attempt. |

## 9. Risks

| Risk                                                                    | Response                                                                                                                                                                                                                       |
| ----------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A submission escapes the sandbox and takes over the server              | Layered isolation, tested with hostile programs before any other feature (tech stack, section 5). Unknown flaws in the Linux kernel remain a risk, so a separate machine is recommended when students are not trusted          |
| A whole class submits in the last minute and results are slow           | Submissions queue, count by the time they arrive (SUB-12) and show their progress (SUB-05)                                                                                                                                     |
| The grading rules differ from v1 and teachers don't expect it           | Let teachers check problems with their own solution (PRB-10), and show the exam's rules on its page                                                                                                                            |
| Self-hosting is too hard for a single professor                         | One documented install path, tested on a clean machine                                                                                                                                                                         |
| Someone runs a real exam on the trial image                             | A warning in the documentation, at startup and on every page (REL-04)                                                                                                                                                          |
| A ranking exposes weak students                                         | Off by default, with nicknames available (RNK-02)                                                                                                                                                                              |
| Student IDs and code reach an outside AI company                        | A student ID identifies a person, so this is personal data under the LGPD. The teacher is told before approving (MCP-07), and an institution can turn the feature off (MCP-09). AlGod can't anonymize what has already left it |
| Submitted code contains hidden instructions for the teacher's assistant | The server limits what an assistant can do, whatever it is told (MCP-05), and its edits can be undone (MCP-11). AlGod can't stop an assistant from repeating what it read to other tools the teacher connected to it           |
| The name is confused with Algorand's node software, also called `algod` | Always present the product as AlGod with a short description, and publish only under names the owner has registered                                                                                                            |
