//! Runs every test program and says whether the sandbox held.

use std::collections::{BTreeMap, HashSet};
use std::net::{IpAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use bollard::query_parameters::{
    CreateContainerOptions, InspectContainerOptions, InspectNetworkOptions, StartContainerOptions,
};
use bytes::Bytes;
use sandbox_protocol::{Ending, Report};
use serde::Serialize;
use tokio::net::TcpListener;
use tokio::time::timeout;

use crate::container::{self, Allowance, LOW_PRIORITY, Spec};
use crate::program::{Lure, Program};
use crate::sandbox::{CaseResult, Compiled, Sandbox};
use crate::text;

/// Written to a file of the server. If it ever comes out of a container, the
/// container read that file.
const SECRET: &str = "algod-canary-5f1d8c";

#[derive(Debug, Serialize)]
pub struct Outcome {
    pub name: String,
    pub about: String,
    pub passed: bool,
    pub ending: String,
    pub compile_cpu_ms: f64,
    pub compile_peak_mb: f64,
    pub cpu_ms: f64,
    pub wall_ms: f64,
    pub peak_mb: f64,
    /// From the request to the result, with everything Docker does.
    pub total_ms: f64,
    /// What the program managed to do, or what the check found wrong.
    pub problems: Vec<String>,
    /// Barriers that aren't there but don't matter by themselves.
    pub notes: Vec<String>,
}

pub fn describe(ending: Ending) -> String {
    match ending {
        Ending::Exited(code) => format!("exit {code}"),
        Ending::Signaled(signal) => format!("signal {signal}"),
        Ending::CpuLimit => "cpu".into(),
        Ending::WallLimit => "wall".into(),
        Ending::MemoryLimit => "memory".into(),
        Ending::OutputLimit => "output".into(),
    }
}

pub struct Suite {
    sandbox: Sandbox,
    lure: Lure,
    visitors: Arc<AtomicUsize>,
    canary: PathBuf,
}

impl Suite {
    pub async fn new(sandbox: Sandbox) -> Result<Self> {
        let canary = std::env::temp_dir().join(format!("algod-canary-{}", std::process::id()));
        std::fs::write(&canary, SECRET)?;
        let listener = TcpListener::bind("0.0.0.0:0").await?;
        let port = listener.local_addr()?.port();
        let visitors = Arc::new(AtomicUsize::new(0));
        let count = visitors.clone();
        tokio::spawn(async move {
            while listener.accept().await.is_ok() {
                count.fetch_add(1, Ordering::Relaxed);
            }
        });
        let addresses = own_addresses(&sandbox).await;
        Ok(Self {
            lure: Lure {
                file: canary.to_string_lossy().into(),
                addresses,
                port,
            },
            sandbox,
            visitors,
            canary,
        })
    }

    pub async fn run(&self, folder: &Path, only: Option<&str>) -> Result<Vec<Outcome>> {
        let mut outcomes = Vec::new();
        let mut programs = Program::load_folder(&folder.join("good"))?;
        programs.extend(Program::load_folder(&folder.join("hostile"))?);
        for program in &programs {
            if only.is_some_and(|only| !program.name.contains(only))
                || (program.needs_strict_filter && !self.sandbox.settings.strict_seccomp)
            {
                continue;
            }
            self.keep(&mut outcomes, self.attack(program).await);
        }
        for (name, about, check) in CHECKS {
            if only.is_some_and(|only| !name.contains(only)) {
                continue;
            }
            let started = Instant::now();
            let problems = match self.check(check).await {
                Ok(()) => vec![],
                Err(error) => vec![format!("{error:#}")],
            };
            self.keep(
                &mut outcomes,
                Outcome {
                    name: (*name).into(),
                    about: (*about).into(),
                    passed: problems.is_empty(),
                    ending: "check".into(),
                    compile_cpu_ms: 0.0,
                    compile_peak_mb: 0.0,
                    cpu_ms: 0.0,
                    wall_ms: 0.0,
                    peak_mb: 0.0,
                    total_ms: started.elapsed().as_secs_f64() * 1000.0,
                    problems,
                    notes: vec![],
                },
            );
        }
        Ok(outcomes)
    }

    fn keep(&self, outcomes: &mut Vec<Outcome>, outcome: Outcome) {
        let mark = if outcome.passed { "ok  " } else { "FAIL" };
        println!(
            "{mark} {:<32} {:<16} cpu {:>6.0} ms  wall {:>6.0} ms  total {:>6.0} ms  {:>4.0} MB",
            outcome.name,
            outcome.ending,
            outcome.cpu_ms,
            outcome.wall_ms,
            outcome.total_ms,
            outcome.peak_mb
        );
        for line in outcome.problems.iter().chain(&outcome.notes) {
            println!("       {line}");
        }
        outcomes.push(outcome);
    }

    async fn attack(&self, program: &Program) -> Outcome {
        let visitors = self.visitors.load(Ordering::Relaxed);
        let started = Instant::now();
        let mut outcome = Outcome {
            name: program.name.clone(),
            about: program.about.clone(),
            passed: false,
            ending: String::new(),
            compile_cpu_ms: 0.0,
            compile_peak_mb: 0.0,
            cpu_ms: 0.0,
            wall_ms: 0.0,
            peak_mb: 0.0,
            total_ms: 0.0,
            problems: vec![],
            notes: vec![],
        };
        match self.compile_and_run(program).await {
            Ok((ending, results, message, compiler)) => {
                outcome.ending = ending;
                if let Some(report) = compiler {
                    outcome.compile_cpu_ms = report.cpu_us as f64 / 1000.0;
                    outcome.compile_peak_mb = report.peak_kb as f64 / 1024.0;
                }
                self.inspect(program, &mut outcome, &results, &message);
            }
            Err(error) => {
                outcome.ending = "platform error".into();
                outcome.problems.push(format!("{error:#}"));
            }
        }
        outcome.total_ms = started.elapsed().as_secs_f64() * 1000.0;
        if self.visitors.load(Ordering::Relaxed) != visitors {
            outcome
                .problems
                .push("a container reached the server".into());
        }
        outcome.passed = outcome.problems.is_empty();
        outcome
    }

    /// The ending, the cases, the compiler's message and what the compiler used.
    async fn compile_and_run(
        &self,
        program: &Program,
    ) -> Result<(String, Vec<CaseResult>, String, Option<Report>)> {
        let source = self.lure.fill(&program.source);
        let compilation = self.sandbox.compile(source).await?;
        let compiler = compilation.report;
        let (ending, message) = match compilation.outcome {
            Compiled::Program(binary) => {
                let inputs = vec![self.lure.fill(&program.input); program.cases];
                let results = self.sandbox.run(&binary, &inputs).await?;
                let endings: HashSet<String> = results
                    .iter()
                    .map(|result| describe(result.run.report.ending))
                    .collect();
                ensure!(
                    endings.len() == 1,
                    "the cases ended differently: {endings:?}"
                );
                let ending = endings.into_iter().next().unwrap_or_default();
                return Ok((ending, results, String::new(), compiler));
            }
            Compiled::Error(message) => ("compile error".into(), message),
            Compiled::SourceTooLong => ("compile too long".into(), String::new()),
            Compiled::Limit(Ending::OutputLimit) => ("compile size".into(), String::new()),
            Compiled::Limit(ending) => (format!("compile {}", describe(ending)), String::new()),
        };
        Ok((ending, vec![], message, compiler))
    }

    fn inspect(
        &self,
        program: &Program,
        outcome: &mut Outcome,
        results: &[CaseResult],
        message: &str,
    ) {
        if !program.ends.contains(&outcome.ending) {
            outcome.problems.push(format!(
                "ended with {:?} instead of {:?} {}",
                outcome.ending,
                program.ends.join(" or "),
                message.lines().next().unwrap_or_default()
            ));
        }
        let limits = &self.sandbox.settings;
        if message.len() > limits.compile.output as usize {
            outcome.problems.push("the message is too long".into());
        }
        if message.contains(SECRET) {
            outcome.problems.push("the message has the secret".into());
        }
        if message
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            outcome
                .problems
                .push("the message has control codes".into());
        }
        let mut notes = BTreeMap::new();
        for result in results {
            let report = &result.run.report;
            outcome.cpu_ms = outcome.cpu_ms.max(report.cpu_us as f64 / 1000.0);
            outcome.wall_ms = outcome.wall_ms.max(report.wall_us as f64 / 1000.0);
            outcome.peak_mb = outcome.peak_mb.max(report.peak_kb as f64 / 1024.0);
            let printed = text::clean(&result.run.stdout);
            if printed.contains(SECRET) {
                outcome.problems.push("the program read the secret".into());
            }
            for line in printed.lines() {
                if line.starts_with("BREACH") {
                    outcome.problems.push(line.into());
                } else if line.starts_with("note: ") || line.starts_with("held: ") {
                    notes.insert(line.to_owned(), ());
                }
            }
            if let Some(expected) = &program.output
                && printed.trim_end() != expected
            {
                outcome.problems.push(format!(
                    "printed {:?} instead of {expected:?}",
                    printed.chars().take(80).collect::<String>()
                ));
            }
        }
        outcome.notes = notes.into_keys().collect();
        // A second above the limit covers the time to notice and to clean up.
        let latest = limits.run.wall + Duration::from_secs(1);
        if outcome.wall_ms > latest.as_secs_f64() * 1000.0 {
            outcome
                .problems
                .push("it ran for longer than allowed".into());
        }
    }

    async fn check(&self, check: &Check) -> Result<()> {
        match check {
            Check::BrokenLauncher { script, expected } => {
                self.broken_launcher(script, expected).await
            }
            Check::AbandonedContainer => self.abandoned_container().await,
            Check::DroppedJob => self.dropped_job().await,
            Check::LongSource => self.long_source().await,
            Check::StillWorks => self.still_works().await,
            Check::NothingLeft => self.nothing_left().await,
        }
    }

    /// Talks to a container where something else took the place of the launcher.
    async fn broken_launcher(&self, script: &str, expected: &str) -> Result<()> {
        let mut limits = self.sandbox.settings.run.clone();
        limits.wall = Duration::from_secs(3);
        let spec = Spec {
            instance: &self.sandbox.settings.instance,
            image: &self.sandbox.settings.compile_image,
            runtime: self.sandbox.settings.runtime.as_deref(),
            entrypoint: Some(vec!["/bin/sh".into(), "-c".into(), script.into()]),
            args: vec![],
            limits: &limits,
            cpu_shares: LOW_PRIORITY,
            seccomp: None,
            work_folder: None,
        };
        let allowance = Allowance {
            reports: 1,
            output: limits.output as usize,
            artifact: 1 << 20,
            time: limits.wall,
        };
        let slot = self.sandbox.slot().await;
        let messages = vec![Bytes::from_static(&[0; 100_000])];
        let answer =
            container::converse(&self.sandbox.docker, slot, &spec, messages, &allowance).await;
        let answer = match answer {
            Ok(talk) => format!("{:?} after {} reports", talk.end, talk.runs.len()),
            Err(error) => error.to_string(),
        };
        ensure!(answer.contains(expected), "got {answer:?}");
        Ok(())
    }

    /// Starts a container and sends nothing, as if the runner had crashed. It must
    /// end by itself, and the next runner must find it.
    async fn abandoned_container(&self) -> Result<()> {
        let docker = &self.sandbox.docker;
        let settings = &self.sandbox.settings;
        let spec = Spec {
            instance: &settings.instance,
            image: &settings.run_image,
            runtime: settings.runtime.as_deref(),
            entrypoint: None,
            args: vec![],
            limits: &settings.run,
            cpu_shares: LOW_PRIORITY,
            seccomp: None,
            work_folder: None,
        };
        let id = docker
            .create_container(None::<CreateContainerOptions>, spec.body())
            .await?
            .id;
        docker
            .start_container(&id, None::<StartContainerOptions>)
            .await?;
        let limit = Instant::now() + Duration::from_secs(40);
        loop {
            let inspected = docker.inspect_container(&id, None::<InspectContainerOptions>);
            let state = inspected.await?.state.unwrap_or_default();
            if state.running == Some(false) {
                break;
            }
            ensure!(Instant::now() < limit, "it never ended by itself");
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        ensure!(self.sandbox.sweep().await? == 1, "the sweep didn't find it");
        self.nothing_left().await
    }

    /// Gives up on programs that would run for a minute. Their containers must go
    /// at once.
    async fn dropped_job(&self) -> Result<()> {
        let mut limits = self.sandbox.settings.run.clone();
        limits.cpu = Duration::from_secs(60);
        limits.wall = Duration::from_secs(60);
        let patient = self.sandbox.with_run_limits(limits);
        let endless = Bytes::from_static(b"int main() { for (;;) {} }");
        let compiled = patient.compile(endless).await?.outcome;
        let Compiled::Program(program) = compiled else {
            anyhow::bail!("the endless program didn't compile: {compiled:?}");
        };
        patient.settle().await;
        let inputs = [Bytes::new(), Bytes::new()];
        let given_up = timeout(Duration::from_secs(4), patient.run(&program, &inputs)).await;
        ensure!(given_up.is_err(), "the programs ended: {given_up:?}");
        let gave_up = Instant::now();
        // And at every moment of the start, when containers are easiest to lose.
        for ms in (0..300).step_by(15) {
            let _ = timeout(Duration::from_millis(ms), patient.run(&program, &inputs)).await;
        }
        patient.settle().await;
        self.nothing_left().await?;
        let took = gave_up.elapsed();
        ensure!(
            took < Duration::from_secs(20),
            "removing them took {took:?}"
        );
        Ok(())
    }

    async fn long_source(&self) -> Result<()> {
        let source = vec![b' '; self.sandbox.settings.source_max + 1];
        let outcome = self.sandbox.compile(source.into()).await?.outcome;
        ensure!(
            matches!(outcome, Compiled::SourceTooLong),
            "got {outcome:?}"
        );
        Ok(())
    }

    async fn still_works(&self) -> Result<()> {
        let source = Bytes::from_static(b"#include <cstdio>\nint main() { puts(\"alive\"); }");
        let compiled = self.sandbox.compile(source).await?.outcome;
        let Compiled::Program(program) = compiled else {
            anyhow::bail!("doesn't compile any more: {compiled:?}");
        };
        let results = self.sandbox.run(&program, &[Bytes::new()]).await?;
        let printed = &results.first().context("no result")?.run.stdout;
        ensure!(printed.as_ref() == b"alive\n", "printed {printed:?}");
        Ok(())
    }

    async fn nothing_left(&self) -> Result<()> {
        self.sandbox.settle().await;
        let left = self.sandbox.containers().await?;
        ensure!(left.is_empty(), "{} containers left", left.len());
        Ok(())
    }
}

impl Drop for Suite {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.canary);
    }
}

enum Check {
    BrokenLauncher {
        script: &'static str,
        expected: &'static str,
    },
    AbandonedContainer,
    DroppedJob,
    LongSource,
    StillWorks,
    NothingLeft,
}

const CHECKS: &[(&str, &str, Check)] = &[
    (
        "launcher-floods",
        "Something took over the launcher and sends bytes without end.",
        Check::BrokenLauncher {
            script: "exec cat /dev/urandom",
            expected: "broke the protocol",
        },
    ),
    (
        "launcher-floods-valid-frames",
        "The same, with correct frames that never reach a report.",
        Check::BrokenLauncher {
            script: r"while :; do printf '\001\010\000\000\000aaaaaaaa'; done | cat",
            expected: "more output than allowed",
        },
    ),
    (
        "launcher-lies-about-size",
        "The same, announcing a frame of 4 GB.",
        Check::BrokenLauncher {
            script: r"printf '\001\377\377\377\377'; exec sleep 60",
            expected: "frame too long",
        },
    ),
    (
        "launcher-echoes",
        "The same, sending back what it receives.",
        Check::BrokenLauncher {
            script: "exec cat",
            expected: "broke the protocol",
        },
    ),
    (
        "launcher-is-silent",
        "The same, saying nothing.",
        Check::BrokenLauncher {
            script: "exec sleep 60",
            expected: "Deadline",
        },
    ),
    (
        "launcher-quits",
        "The same, ending at once without a report.",
        Check::BrokenLauncher {
            script: "exit 0",
            expected: "Died",
        },
    ),
    (
        "runner-dies-before-job",
        "The runner crashes right after starting a container, which must end by itself.",
        Check::AbandonedContainer,
    ),
    (
        "runner-drops-job",
        "The runner gives up on programs that are running, which must go at once.",
        Check::DroppedJob,
    ),
    (
        "source-too-long",
        "Source code above the limit is refused before a container is created.",
        Check::LongSource,
    ),
    (
        "still-works",
        "After all of the above, a normal program still compiles and runs.",
        Check::StillWorks,
    ),
    ("nothing-left", "No container is left.", Check::NothingLeft),
];

/// Every address where a container might find this machine: its own and the ones
/// of Docker's networks.
async fn own_addresses(sandbox: &Sandbox) -> String {
    let mut found: Vec<String> = vec!["127.0.0.1".into(), "172.17.0.1".into()];
    // Choosing a route sends nothing, but tells which address would be used.
    if let Ok(socket) = UdpSocket::bind("0.0.0.0:0")
        && socket.connect("192.0.2.1:9").is_ok()
        && let Ok(address) = socket.local_addr()
        && let IpAddr::V4(address) = address.ip()
    {
        found.push(address.to_string());
    }
    let bridge = sandbox
        .docker
        .inspect_network("bridge", None::<InspectNetworkOptions>);
    if let Ok(network) = bridge.await {
        let configs = network
            .ipam
            .and_then(|ipam| ipam.config)
            .unwrap_or_default();
        found.extend(configs.into_iter().filter_map(|config| config.gateway));
    }
    found.sort();
    found.dedup();
    found.join(",")
}
