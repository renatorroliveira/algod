# AlGod v2: Business Requirements Document

| Field        | Value                            |
| ------------ | -------------------------------- |
| Status       | Draft v0.1                       |
| Owner        | Renato Oliveira                  |
| Last updated | 2026-12-23                       |
| Based on     | AlGod v1.5.0, branch `v1-legacy` |
| Related      | [TECH-STACK.md](TECH-STACK.md)   |

## 1. Summary

AlGod runs programming exams and competitions. Teachers write problems with evaluation cases and combine them into exams. Students open an exam with a password and submit code. The system grades it and produces reports.

v2 keeps the features of v1 with one major change: **submitted code is compiled and run on the server, in a sandbox.** Smaller differences, such as fixes and owner decisions, are marked in each requirement. In v1, students downloaded a grader program, ran it on their own computer, and pasted the code it printed into the website. The server never saw the program run.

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

| Origin       | Meaning                                                                           |
| ------------ | --------------------------------------------------------------------------------- |
| **v1**       | v1 works this way                                                                 |
| **v1 fix**   | v1 intended this, but the feature was missing, broken or unsafe                   |
| **Sandbox**  | Follows directly from grading on the server                                       |
| **Owner**    | Decided by the owner on 2026-12-23                                                |
| **Proposed** | Fills a gap v1 leaves open. **Not approved: the owner must confirm or change it** |

## 4. Roles

Each role includes the permissions of the ones above it. v1 stored only a number; the names are new.

| Role          | v1 level | Can do                                                            |
| ------------- | -------- | ----------------------------------------------------------------- |
| Visitor       | none     | Register, sign in, recover a password                             |
| Student       | 1        | Take exams, see own results, edit own profile                     |
| Teacher       | 3        | Manage problems, evaluation cases and exams; see reports and logs |
| Coordinator   | 5        | Create disciplines and manage their own                           |
| Administrator | 6        | Manage every discipline; manage users (ACC-07)                    |

## 5. Glossary

| Term            | v1 term (pt-BR) | Meaning                                                         |
| --------------- | --------------- | --------------------------------------------------------------- |
| Discipline      | Disciplina      | A course or subject that groups problems and exams              |
| Problem         | Problema        | A programming task                                              |
| Evaluation case | Caso de teste   | Inputs for a problem and the outputs a correct program produces |
| Exam            | Prova           | A timed set of problems. v1's code calls it "Test"              |
| Question        | Questão         | A problem attached to an exam, with a number and a weight       |
| Attempt         | Tentativa       | A submission that counts toward the question's limit            |
| Attenuation     | Atenuação       | Factor that lowers the value of each further attempt            |
| Student ID      | Matrícula       | The institution's registration number for the student           |

## 6. Requirements

### 6.1 Accounts

| ID     | Requirement                                                                                                                                 | Origin   |
| ------ | ------------------------------------------------------------------------------------------------------------------------------------------- | -------- |
| ACC-01 | Anyone can register with full name, e-mail, student ID and password, all required. New accounts are students.                               | v1       |
| ACC-02 | Users sign in with e-mail and password. A failed sign-in doesn't say which one was wrong.                                                   | v1       |
| ACC-03 | E-mail and student ID are unique in an installation.                                                                                        | Proposed |
| ACC-04 | Password recovery sends a single-use link that expires. The current password keeps working until the link is used.                          | v1 fix   |
| ACC-05 | Users edit their own profile. They can't raise their own role.                                                                              | v1       |
| ACC-06 | Nobody can create or promote an account above their own role. v1 checked this only when creating accounts and when users edited themselves. | v1 fix   |
| ACC-07 | Administrators can list users and change their role. v1 had the rule but no screen.                                                         | Proposed |
| ACC-08 | The installation provides a way to create the first administrator.                                                                          | Proposed |
| ACC-09 | The server checks the role on every page's data and on every action.                                                                        | v1 fix   |
| ACC-10 | Users can save their profile without typing the password again, unless they are changing it. v1 always asked for it.                        | Proposed |

### 6.2 Disciplines

| ID     | Requirement                                                                                   | Origin |
| ------ | --------------------------------------------------------------------------------------------- | ------ |
| DIS-01 | Coordinators create disciplines with a name and a code, and edit or delete the ones they own. | v1     |
| DIS-02 | Administrators edit or delete any discipline. Editing one doesn't change its owner.           | v1 fix |
| DIS-03 | There is no enrollment: signed-in users see the visible exams of every discipline.            | v1     |
| DIS-04 | Deleting anything in the system hides it and keeps the data.                                  | v1     |

### 6.3 Problems and evaluation cases

| ID     | Requirement                                                                                                                           | Origin   |
| ------ | ------------------------------------------------------------------------------------------------------------------------------------- | -------- |
| PRB-01 | Teachers create, edit and delete problems: title, description, difficulty (a whole number) and discipline, all required.              | v1       |
| PRB-02 | The problem list filters by discipline and title together, shows the number of evaluation cases, and flags zero.                      | v1 fix   |
| PRB-03 | Problem descriptions and exam instructions support formatting and can be previewed. They can never run scripts in a reader's browser. | v1 fix   |
| PRB-04 | A problem has evaluation cases. Each is a list of inputs and a list of expected outputs, and each value has a data type.              | v1       |
| PRB-05 | Values are entered one by one, so any character is allowed and every value has a type.                                                | v1 fix   |
| PRB-06 | Only problems with at least one evaluation case can be added to an exam. v1 silently left them out of the grader.                     | Proposed |

### 6.4 Exams

| ID     | Requirement                                                                                                                                                                 | Origin   |
| ------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- |
| EXM-01 | Teachers create, edit and delete exams: title, instructions, password, visible period, open period, attempts per question, attenuation, activity log on or off, discipline. | v1       |
| EXM-02 | Each period must start before it ends, and the open period must fall inside the visible one.                                                                                | Proposed |
| EXM-03 | Teachers add problems to an exam with a question number and a weight, change both, and remove problems. A problem appears once per exam.                                    | v1       |
| EXM-04 | During the visible period, signed-in users see the exam's discipline, title, dates and instructions, even before it opens or after it closes.                               | v1       |
| EXM-05 | Opening an exam needs its password. Leaving the password blank while editing keeps the current one.                                                                         | v1 fix   |
| EXM-06 | The server enforces the open period, the password and the attempt limit when the exam is opened and on every submission.                                                    | v1 fix   |
| EXM-07 | The exam page shows the closing time, attempt limit, attenuation, the maximum score of each attempt, the instructions, and the questions in order.                          | v1       |
| EXM-08 | Each question shows its number, title, weight, description, attempts used and current score, plus the latest submission's result, time, IP address and code.                | v1       |
| EXM-09 | A student who tries to open an exam outside its open period doesn't enter its report.                                                                                       | v1 fix   |
| EXM-10 | After an exam closes, it appears in the student's "My exams" with the final grade, the score of each question and the submitted code.                                       | v1       |

### 6.5 Submission and grading

| ID     | Requirement                                                                                                                                                                                           | Origin   |
| ------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- |
| SUB-01 | Students submit C++ source code on the exam page. They download, install and run nothing.                                                                                                             | Sandbox  |
| SUB-02 | The server compiles the code and runs it against every evaluation case of the problem, in a sandbox.                                                                                                  | Sandbox  |
| SUB-03 | Submitted code can't reach the network, the server, other submissions or the expected outputs, and can't slow down the website.                                                                       | Sandbox  |
| SUB-04 | Compile time, run time, memory, output size and source size are limited. The installation sets the limits.                                                                                            | Sandbox  |
| SUB-05 | Students see the progress of a submission and its result without reloading the page.                                                                                                                  | Sandbox  |
| SUB-06 | Every submission is kept, with its source, result, time and IP address. v1 kept the latest one, and earlier ones only in the optional log. SCO-02 needs them all.                                     | Owner    |
| SUB-07 | Programs read the inputs from standard input and write the answers to standard output.                                                                                                                | Proposed |
| SUB-08 | The grade of an attempt is 100 × passed cases ÷ total cases. v1's grader returned a whole number from 0 to 100 by a formula that isn't in the repo.                                                   | Proposed |
| SUB-09 | Code that doesn't compile shows the compiler's message and doesn't use an attempt. In v1, students compiled locally before submitting.                                                                | Proposed |
| SUB-10 | Wrong answers, crashes and exceeded limits use an attempt.                                                                                                                                            | Proposed |
| SUB-11 | A failure of the platform never uses an attempt. The submission is graded again.                                                                                                                      | Proposed |
| SUB-12 | A submission received before closing time counts, even if grading finishes later.                                                                                                                     | Proposed |
| SUB-13 | Students see which cases passed or failed and why (wrong answer, crash, time, memory), but not the inputs or the expected outputs.                                                                    | Proposed |
| SUB-14 | A student has at most one submission waiting per question. It reserves an attempt when it arrives, and the attempt is given back if the code doesn't compile (SUB-09) or the platform fails (SUB-11). | Proposed |

### 6.6 Scoring

| ID     | Requirement                                                                                                                               | Origin   |
| ------ | ----------------------------------------------------------------------------------------------------------------------------------------- | -------- |
| SCO-01 | Attempt score = grade × attenuation ^ number of earlier attempts. With attenuation 0.5, attempts are worth at most 100, 50, 25 and so on. | v1       |
| SCO-02 | The installation chooses how attempts become the question's score: **best** (default), **last** or **average**. v1 always used the last.  | Owner    |
| SCO-03 | Average is the mean of the attempt scores after attenuation.                                                                              | Proposed |
| SCO-04 | An exam keeps the setting that was active when it first opened, so changing it never alters past grades.                                  | Proposed |
| SCO-05 | Final grade = 100 × Σ(question score × weight) ÷ Σ(100 × weight). A question with no attempt scores 0.                                    | v1       |
| SCO-06 | Students and teachers see the same final grade. v1 showed students an average that ignored weights.                                       | v1 fix   |

Example with attenuation 0.5 and three attempts graded 60, 100 and 40:

| Attempt | Grade | Attempt score |
| ------- | ----- | ------------- |
| 1       | 60    | 60            |
| 2       | 100   | 50            |
| 3       | 40    | 10            |

The question scores **60** with best, **10** with last and **40** with average.

Final grade example: two questions score 100 and 50, with weights 2 and 3. The accumulated score is 350 of 500, so the final grade is 70.

### 6.7 Reports

| ID     | Requirement                                                                                                                                                       | Origin   |
| ------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------- |
| REP-01 | Each exam has a report with the number of questions, maximum accumulated score, number of students, and class averages of the accumulated score and final grade.  | v1       |
| REP-02 | For each student it shows student ID, name, accumulated score, final grade, questions delivered and delivery grade (100 × delivered ÷ questions), sorted by name. | v1       |
| REP-03 | A question counts as delivered when it has at least one attempt. v1 checked whether the source was longer than 50 characters.                                     | Proposed |
| REP-04 | Students who opened the exam and submitted nothing appear with 0 and count in the averages. Students who never opened it don't appear.                            | v1       |
| REP-05 | The report exports to CSV with the same data and opens correctly in common spreadsheet programs, including accents and commas.                                    | v1 fix   |
| REP-06 | Teachers can open the code and result of every submission from the report. v1 showed them only in the activity log, when it was on.                               | Proposed |

### 6.8 Activity log

| ID     | Requirement                                                                                                                       | Origin |
| ------ | --------------------------------------------------------------------------------------------------------------------------------- | ------ |
| LOG-01 | When the log is on for an exam, the system records each time a student opens it and each submission.                              | v1     |
| LOG-02 | Teachers see the log grouped by student, newest first: time, IP address, question, score, message and, for submissions, the code. | v1     |

### 6.9 Whole product

| ID     | Requirement                                                                                                                                    | Origin   |
| ------ | ---------------------------------------------------------------------------------------------------------------------------------------------- | -------- |
| GEN-01 | Every screen, message and e-mail is available in English and Brazilian Portuguese. Users can switch, and more languages can be added later.    | Owner    |
| GEN-02 | Every page meets WCAG 2.2 level AA, including the code editor and live results.                                                                | Owner    |
| GEN-03 | An institution can host the product on its own server, with no paid service. Only password recovery needs an outside system: an e-mail server. | Owner    |
| GEN-04 | The website and its API share one address and accept requests only from it.                                                                    | Owner    |
| GEN-05 | v1 data is not migrated. Its database schema isn't in the repo.                                                                                | Proposed |

## 7. Out of scope

v1 has none of these, and nobody has asked for them yet:

- programming languages other than C++
- rankings and leaderboards. A competition runs as an exam.
- enrollment in disciplines or classes
- plagiarism detection
- integration with learning platforms such as Moodle

## 8. Open decisions

Besides every requirement marked **Proposed**, these need an answer:

| ID   | Question                                                                                                                                            | v1 behavior                              |
| ---- | --------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- |
| OD-1 | Should only a discipline's owner manage its problems and exams?                                                                                     | Any teacher can edit any problem or exam |
| OD-2 | How strictly are outputs compared? For example, extra spaces, or 0.1 against 0.10000.                                                               | Unknown: the grader isn't in the repo    |
| OD-3 | Can teachers run a reference solution against a problem before using it in an exam?                                                                 | Not possible                             |
| OD-4 | Do competitions need a live ranking? If so, it leaves section 7.                                                                                    | None                                     |
| OD-5 | How long are student IDs, IP addresses and submitted code kept, and who can delete them? In Brazil this falls under the data protection law (LGPD). | Kept forever                             |

## 9. Risks

| Risk                                                          | Response                                                                                   |
| ------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| A submission escapes the sandbox and takes over the server    | Layered isolation, designed and tested before any other feature (tech stack, section 5)    |
| A whole class submits in the last minute and results are slow | Submissions queue, count by the time they arrive (SUB-12) and show their progress (SUB-05) |
| The grading rules differ from v1 and teachers don't expect it | Settle SUB-07, SUB-08 and OD-2 with teachers before building the grader                    |
| Self-hosting is too hard for a single professor               | One documented install path, tested on a clean machine                                     |
