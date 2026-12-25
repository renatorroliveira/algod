//! Prototype of the AlGod sandbox (S-1 to S-3 in docs/TECH-STACK.md).

mod bench;
mod container;
mod frames;
mod program;
mod sandbox;
mod settings;
mod suite;
mod text;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result, anyhow, bail};
use bollard::Docker;
use clap::{Args, Parser, Subcommand};
use tokio::signal::unix::{SignalKind, signal};

use crate::sandbox::{Compiled, Sandbox};
use crate::settings::Settings;

#[derive(Parser)]
#[command(about = "Compiles and runs untrusted C++ in Docker containers")]
struct Cli {
    #[command(flatten)]
    options: Options,
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Options {
    /// Docker runtime, such as "runsc" for gVisor
    #[arg(long, global = true)]
    runtime: Option<String>,
    /// Use Docker's list of allowed system calls instead of ours
    #[arg(long, global = true)]
    docker_filter: bool,
    /// Run all cases of a submission in one container
    #[arg(long, global = true)]
    share_container: bool,
    /// Name of this runner. "sweep" only removes containers with the same name
    #[arg(long, global = true, default_value = "prototype")]
    instance: String,
    /// Containers at the same time. One for each processor if absent
    #[arg(long, global = true)]
    slots: Option<usize>,
}

#[derive(Subcommand)]
enum Command {
    /// Compile a file and run it, once for each input
    Try {
        source: PathBuf,
        #[arg(long)]
        input: Vec<String>,
    },
    /// Run the test programs and report whether the sandbox held
    Suite {
        #[arg(long, default_value = "programs")]
        programs: PathBuf,
        /// Only the tests with this in their name
        #[arg(long)]
        only: Option<String>,
        /// Save the results as JSON
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Measure a class submitting at once
    Class {
        #[arg(long, default_value_t = 60)]
        submissions: usize,
        #[arg(long, default_value_t = 10)]
        cases: usize,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Measure how much hostile programs slow down a normal container
    Neighbor {
        #[arg(long, default_value_t = 5)]
        rounds: usize,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Remove containers a crashed runner left behind
    Sweep,
}

impl Options {
    fn settings(&self) -> Settings {
        let mut default = Settings::default();
        if self.runtime.as_deref().is_some_and(|r| r.contains("runsc")) {
            // gVisor's own threads count too, and it needs dozens of them.
            default.compile.processes = 512;
            default.run.processes = 512;
        }
        Settings {
            instance: self.instance.clone(),
            runtime: self.runtime.clone(),
            strict_seccomp: !self.docker_filter,
            share_container: self.share_container,
            slots: self.slots.unwrap_or(default.slots).max(1),
            ..default
        }
    }
}

#[tokio::main]
async fn main() -> Result<ExitCode> {
    let cli = Cli::parse();
    let docker = Docker::connect_with_defaults().context("can't reach Docker")?;
    let sandbox = Sandbox::new(docker, cli.options.settings())?;
    let mut stop = signal(SignalKind::terminate())?;
    let result = tokio::select! {
        result = run(&sandbox, cli.command) => result,
        _ = tokio::signal::ctrl_c() => Err(anyhow!("interrupted")),
        _ = stop.recv() => Err(anyhow!("asked to stop")),
    };
    // Containers are removed in the background. Leaving earlier would abandon them.
    sandbox.settle().await;
    result
}

async fn run(sandbox: &Sandbox, command: Command) -> Result<ExitCode> {
    sandbox.check_docker().await?;
    let mut code = ExitCode::SUCCESS;
    match command {
        Command::Try { source, input } => try_source(sandbox, source, input).await?,
        Command::Suite {
            programs,
            only,
            out,
        } => {
            sandbox.sweep().await?;
            let suite = suite::Suite::new(sandbox.clone()).await?;
            let outcomes = suite.run(&programs, only.as_deref()).await?;
            let passed = outcomes.iter().filter(|outcome| outcome.passed).count();
            println!("{passed} of {} held", outcomes.len());
            if passed < outcomes.len() {
                code = ExitCode::FAILURE;
            }
            save(out, &outcomes)?;
        }
        Command::Class {
            submissions,
            cases,
            out,
        } => {
            let result = bench::class(sandbox, submissions, cases).await?;
            println!(
                "{submissions} submissions with {cases} cases, {} slots, {}: {:.1} s",
                result.slots,
                if result.share_container {
                    "one container for each submission"
                } else {
                    "one container for each case"
                },
                result.total_s
            );
            println!("wait for the result, ms   {}", result.wait_ms);
            println!("compiler's cpu, ms        {}", result.compile_cpu_ms);
            println!("program's cpu, ms         {}", result.case_cpu_ms);
            println!("create a container, ms    {}", result.create_ms);
            println!("start a container, ms     {}", result.start_ms);
            save(out, &result)?;
        }
        Command::Neighbor { rounds, out } => {
            let result = bench::neighbor(sandbox, rounds).await?;
            println!("alone, ms                 {}", result.alone_ms);
            println!(
                "beside {:>2} attackers, ms   {}",
                result.attackers, result.beside_attack_ms
            );
            save(out, &result)?;
        }
        Command::Sweep => println!("removed {} containers", sandbox.sweep().await?),
    }
    Ok(code)
}

async fn try_source(sandbox: &Sandbox, source: PathBuf, input: Vec<String>) -> Result<()> {
    let source = std::fs::read(&source).with_context(|| format!("{}", source.display()))?;
    let compiled = sandbox.compile(source.into()).await?;
    let program = match compiled.outcome {
        Compiled::Program(program) => program,
        Compiled::Error(message) => bail!("it doesn't compile:\n{message}"),
        Compiled::Limit(ending) => bail!("compiling passed a limit: {ending:?}"),
        Compiled::SourceTooLong => bail!("the source is too long"),
    };
    println!(
        "compiled: {} bytes, {:?}, {:?}",
        program.len(),
        compiled.report,
        compiled.timing
    );
    let mut inputs: Vec<_> = input.into_iter().map(Into::into).collect();
    if inputs.is_empty() {
        inputs.push(Default::default());
    }
    for (number, result) in sandbox.run(&program, &inputs).await?.iter().enumerate() {
        println!(
            "case {}: {:?} in {:.12}, {:?}",
            number + 1,
            result.run.report,
            result.container,
            result.timing
        );
        print!("{}", text::clean(&result.run.stdout));
        eprint!("{}", text::clean(&result.run.stderr));
    }
    Ok(())
}

fn save(path: Option<PathBuf>, result: &impl serde::Serialize) -> Result<()> {
    if let Some(path) = path {
        let json = serde_json::to_string_pretty(result)? + "\n";
        std::fs::write(&path, json).with_context(|| format!("can't write {}", path.display()))?;
    }
    Ok(())
}
