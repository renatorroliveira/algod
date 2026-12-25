//! What the rest of AlGod would call: compile a source, run a program.

use std::sync::Arc;
use std::time::Duration;

use bollard::Docker;
use bollard::query_parameters::ListContainersOptionsBuilder;
use bytes::Bytes;
use futures_util::future::try_join_all;
use sandbox_protocol::{Ending, JobHeader, JobKind, Report};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::container::{
    self, Allowance, Conversation, End, LABEL, LOW_PRIORITY, PlatformError, Run, Spec, Timing,
};
use crate::settings::{Limits, Settings};
use crate::text;

const SECCOMP: &str = include_str!("../../images/seccomp-run.json");

/// The compile command. Students see it, so they can reproduce it.
const COMPILER: [&str; 12] = [
    "/usr/local/bin/g++",
    "-std=c++20",
    "-O2",
    "-static",
    "-s",
    "-pipe",
    "-Wall",
    "-fmax-errors=20",
    "-fdiagnostics-color=never",
    "-o",
    "program",
    "main.cpp",
];

/// Room for starting and removing containers on a busy server, on top of the
/// limits of the program.
const SLACK: Duration = Duration::from_secs(20);

#[derive(Clone)]
pub struct Sandbox {
    pub docker: Docker,
    pub settings: Arc<Settings>,
    seccomp: Arc<str>,
    slots: Arc<Semaphore>,
}

#[derive(Debug)]
pub enum Compiled {
    Program(Bytes),
    /// The code doesn't compile. The message is for the student.
    Error(String),
    /// Compiling took too much time or memory, or the program is too large
    /// (`OutputLimit`).
    Limit(Ending),
    SourceTooLong,
}

#[derive(Debug)]
pub struct Compilation {
    pub outcome: Compiled,
    pub report: Option<Report>,
    pub timing: Timing,
}

/// What to do about a case whose container ended before the launcher reported.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Retry,
    Blame(Ending),
    Platform,
}

/// `again` says that the same case already lost a container. `launcher_exposed`
/// says that the program may be able to end the launcher, which only happens
/// under gVisor or without our filter.
fn judge(out_of_memory: bool, exit_code: i64, again: bool, launcher_exposed: bool) -> Verdict {
    match (out_of_memory, launcher_exposed, again) {
        // It can also be the whole machine that ran out of memory. A second time
        // at the same case leaves little doubt.
        (true, _, false) | (false, true, false) => Verdict::Retry,
        (true, _, true) => Verdict::Blame(Ending::MemoryLimit),
        (false, true, true) => Verdict::Blame(crash(exit_code)),
        (false, false, _) => Verdict::Platform,
    }
}

#[derive(Debug)]
pub struct CaseResult {
    pub run: Run,
    /// The container this case ran in.
    pub container: String,
    /// Set on the first case of each container.
    pub timing: Option<Timing>,
}

impl Sandbox {
    pub fn new(docker: Docker, settings: Settings) -> anyhow::Result<Self> {
        // Docker wants the profile in one line, without comments.
        let profile: serde_json::Value = serde_json::from_str(SECCOMP)?;
        Ok(Self {
            docker,
            slots: Arc::new(Semaphore::new(settings.slots)),
            settings: Arc::new(settings),
            seccomp: profile.to_string().into(),
        })
    }

    /// The same sandbox, slots included, with other limits for programs.
    pub fn with_run_limits(&self, run: Limits) -> Self {
        Self {
            settings: Arc::new(Settings {
                run,
                ..(*self.settings).clone()
            }),
            ..self.clone()
        }
    }

    pub async fn slot(&self) -> OwnedSemaphorePermit {
        let slot = self.slots.clone().acquire_owned().await;
        slot.expect("the semaphore is never closed")
    }

    /// Waits until every container is gone.
    pub async fn settle(&self) {
        let all = self.settings.slots as u32;
        drop(self.slots.acquire_many(all).await);
    }

    /// Removes what an earlier runner left behind. Call it before taking jobs.
    pub async fn sweep(&self) -> Result<usize, PlatformError> {
        let leftovers = self.containers().await?;
        for id in &leftovers {
            container::remove(&self.docker, id).await;
        }
        Ok(leftovers.len())
    }

    /// All containers of this runner that Docker knows, running or not.
    pub async fn containers(&self) -> Result<Vec<String>, PlatformError> {
        let options = ListContainersOptionsBuilder::default()
            .all(true)
            .filters(&[("label", vec![format!("{LABEL}={}", self.settings.instance)])].into())
            .build();
        let found = self.docker.list_containers(Some(options)).await?;
        Ok(found.into_iter().filter_map(|c| c.id).collect())
    }

    /// Refuses to work with a Docker that would ignore the limits, as rootless
    /// Docker does without systemd.
    pub async fn check_docker(&self) -> Result<(), PlatformError> {
        let info = self.docker.info().await?;
        let has = |value: Option<bool>| value == Some(true);
        let cgroups_v2 = info
            .cgroup_version
            .is_some_and(|version| version.to_string() == "2");
        let driver = info.cgroup_driver.map(|driver| driver.to_string());
        let options = info.security_options.unwrap_or_default();
        let missing: Vec<&str> = [
            (cgroups_v2, "cgroups v2"),
            (
                driver.is_some_and(|driver| !driver.is_empty() && driver != "none"),
                "cgroup driver",
            ),
            (has(info.memory_limit), "memory limits"),
            (has(info.swap_limit), "swap limits"),
            (has(info.cpu_cfs_quota), "processor limits"),
            (has(info.pids_limit), "process limits"),
            (
                options.iter().any(|option| option.contains("seccomp")),
                "system call filters",
            ),
        ]
        .into_iter()
        .filter_map(|(present, name)| (!present).then_some(name))
        .collect();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(PlatformError::Unsafe(format!(
                "no {}",
                missing.join(", no ")
            )))
        }
    }

    pub async fn compile(&self, source: Bytes) -> Result<Compilation, PlatformError> {
        if source.len() > self.settings.source_max {
            return Ok(Compilation {
                outcome: Compiled::SourceTooLong,
                report: None,
                timing: Timing::default(),
            });
        }
        let mut talk = self.talk_to_compiler(source.clone()).await?;
        if is_doubtful(&talk) {
            talk = self.talk_to_compiler(source).await?;
        }
        let run = talk.runs.pop();
        let outcome = match (&run, talk.end) {
            (Some(run), _) => match run.report.ending {
                Ending::Exited(0) if talk.artifact.is_empty() => {
                    return Err(PlatformError::Protocol("no program after compiling"));
                }
                Ending::Exited(0) => Compiled::Program(talk.artifact),
                Ending::Exited(_) => Compiled::Error(text::clean(&run.stderr)),
                ending => Compiled::Limit(ending),
            },
            (
                None,
                End::Died {
                    out_of_memory: true,
                    ..
                },
            ) => Compiled::Limit(Ending::MemoryLimit),
            (None, end) => return Err(no_report(end)),
        };
        Ok(Compilation {
            outcome,
            report: run.map(|run| run.report),
            timing: talk.timing,
        })
    }

    async fn talk_to_compiler(&self, source: Bytes) -> Result<Conversation, PlatformError> {
        let limits = &self.settings.compile;
        let header = JobHeader {
            kind: JobKind::Compile,
            payload_len: source.len() as u32,
            cases: 1,
            artifact_max: self.settings.program_max,
            ..base_header(limits, 1)
        };
        let spec = Spec {
            instance: &self.settings.instance,
            image: &self.settings.compile_image,
            runtime: self.settings.runtime.as_deref(),
            entrypoint: None,
            args: COMPILER.map(String::from).to_vec(),
            limits,
            cpu_shares: LOW_PRIORITY,
            // The compiler needs far more system calls than a student's program.
            seccomp: None,
            work_folder: Some(self.settings.work_folder),
        };
        let allowance = Allowance {
            reports: 1,
            output: limits.output as usize,
            artifact: self.settings.program_max as usize,
            time: limits.wall + SLACK,
        };
        let messages = vec![Bytes::copy_from_slice(&header.encode()), source];
        let slot = self.slot().await;
        container::converse(&self.docker, slot, &spec, messages, &allowance).await
    }

    /// Runs a program once for each input.
    pub async fn run(
        &self,
        program: &Bytes,
        inputs: &[Bytes],
    ) -> Result<Vec<CaseResult>, PlatformError> {
        if self.settings.share_container {
            return self.run_together(program, inputs).await;
        }
        // Polled together here instead of spawned, so giving up on the submission
        // gives up on all of them.
        let cases = inputs
            .iter()
            .map(|input| self.run_together(program, std::slice::from_ref(input)));
        Ok(try_join_all(cases).await?.into_iter().flatten().collect())
    }

    /// Runs all inputs in one container. If the container dies, the case that was
    /// running gets the blame and the rest continue in a new one.
    async fn run_together(
        &self,
        program: &Bytes,
        inputs: &[Bytes],
    ) -> Result<Vec<CaseResult>, PlatformError> {
        let mut results: Vec<CaseResult> = Vec::with_capacity(inputs.len());
        let mut died_at = None;
        while results.len() < inputs.len() {
            let talk = self
                .run_container(program, &inputs[results.len()..], LOW_PRIORITY)
                .await?;
            let mut timing = Some(talk.timing);
            let case = results.len() + talk.runs.len();
            let ending = match talk.end {
                End::Complete => None,
                End::Died {
                    out_of_memory,
                    exit_code,
                    ..
                } => {
                    let again = died_at.replace(case) == Some(case);
                    match judge(out_of_memory, exit_code, again, self.launcher_exposed()) {
                        Verdict::Retry => None,
                        Verdict::Blame(ending) => Some(ending),
                        Verdict::Platform => return Err(no_report(talk.end)),
                    }
                }
                End::Deadline => return Err(no_report(talk.end)),
            };
            let blamed = ending.map(|ending| Run {
                report: Report {
                    ending,
                    cpu_us: 0,
                    wall_us: 0,
                    peak_kb: 0,
                },
                stdout: Bytes::new(),
                stderr: Bytes::new(),
            });
            results.extend(talk.runs.into_iter().chain(blamed).map(|run| CaseResult {
                run,
                container: talk.container.clone(),
                timing: timing.take(),
            }));
        }
        Ok(results)
    }

    fn launcher_exposed(&self) -> bool {
        self.settings.runtime.is_some() || !self.settings.strict_seccomp
    }

    /// One container, some cases, no interpretation.
    pub async fn run_container(
        &self,
        program: &Bytes,
        inputs: &[Bytes],
        cpu_shares: i64,
    ) -> Result<Conversation, PlatformError> {
        let limits = &self.settings.run;
        let header = JobHeader {
            kind: JobKind::Run,
            payload_len: program.len() as u32,
            cases: inputs.len() as u32,
            ..base_header(limits, inputs.len())
        };
        let mut messages = vec![Bytes::copy_from_slice(&header.encode()), program.clone()];
        for input in inputs {
            messages.push(Bytes::copy_from_slice(&(input.len() as u32).to_le_bytes()));
            messages.push(input.clone());
        }
        let spec = Spec {
            instance: &self.settings.instance,
            image: &self.settings.run_image,
            runtime: self.settings.runtime.as_deref(),
            entrypoint: None,
            args: Vec::new(),
            limits,
            cpu_shares,
            seccomp: self.settings.strict_seccomp.then_some(&*self.seccomp),
            work_folder: None,
        };
        let allowance = Allowance {
            reports: inputs.len(),
            output: limits.output as usize,
            artifact: 0,
            time: total_wall(limits, inputs.len()) + SLACK,
        };
        let slot = self.slot().await;
        container::converse(&self.docker, slot, &spec, messages, &allowance).await
    }
}

/// Real time all cases may take together, with a moment between them.
fn total_wall(limits: &Limits, cases: usize) -> Duration {
    (limits.wall + Duration::from_millis(500)) * cases as u32
}

fn base_header(limits: &Limits, cases: usize) -> JobHeader {
    JobHeader {
        kind: JobKind::Run,
        payload_len: 0,
        cases: 0,
        cpu_ms: limits.cpu.as_millis() as u32,
        wall_ms: limits.wall.as_millis() as u32,
        output_max: limits.output,
        artifact_max: 0,
        // Shorter than the runner's own deadline, which is the last resort.
        deadline_ms: (total_wall(limits, cases) + SLACK / 2).as_millis() as u32,
    }
}

/// The crash of a program that took its container with it. Docker reports the end
/// by a signal as 128 plus its number.
fn crash(exit_code: i64) -> Ending {
    match u8::try_from(exit_code) {
        Ok(code @ 129..=192) => Ending::Signaled(code - 128),
        Ok(code) => Ending::Exited(code),
        Err(_) => Ending::Exited(u8::MAX),
    }
}

/// Whether a busy machine could have ended this compilation instead of the code: it
/// ran out of memory as a whole, or left the compiler waiting. A second time leaves
/// little doubt.
fn is_doubtful(talk: &Conversation) -> bool {
    let out_of_memory = matches!(
        talk.end,
        End::Died {
            out_of_memory: true,
            ..
        }
    );
    let waited = |run: &Run| run.report.ending == Ending::WallLimit;
    out_of_memory || talk.runs.iter().any(waited)
}

/// Why there is no report, when that isn't the program's fault.
fn no_report(end: End) -> PlatformError {
    match end {
        End::Died {
            fault: Some(fault), ..
        } => PlatformError::Launcher(fault),
        End::Died { exit_code, .. } => PlatformError::NoReport(exit_code),
        // The launcher ends slow programs long before this. If it couldn't, the
        // platform is the one in trouble.
        End::Deadline => PlatformError::Slow("finish"),
        End::Complete => PlatformError::Protocol("fewer reports than expected"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_protected_launcher_only_dies_by_the_platforms_fault() {
        for again in [false, true] {
            assert_eq!(judge(false, 137, again, false), Verdict::Platform);
        }
    }

    #[test]
    fn an_exposed_launcher_that_dies_twice_is_a_crash() {
        assert_eq!(judge(false, 143, false, true), Verdict::Retry);
        assert_eq!(
            judge(false, 143, true, true),
            Verdict::Blame(Ending::Signaled(15))
        );
        assert_eq!(
            judge(false, 2, true, true),
            Verdict::Blame(Ending::Exited(2))
        );
    }

    #[test]
    fn running_out_of_memory_twice_is_the_programs_fault() {
        for exposed in [false, true] {
            assert_eq!(judge(true, 137, false, exposed), Verdict::Retry);
            assert_eq!(
                judge(true, 137, true, exposed),
                Verdict::Blame(Ending::MemoryLimit)
            );
        }
    }
}
