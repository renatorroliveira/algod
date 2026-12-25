//! One conversation with one container, from creation to removal.
//!
//! Everything read here is hostile. It is counted, limited and never used as a
//! path, a command or a size to allocate.

use std::collections::HashMap;
use std::convert::Infallible;
use std::time::{Duration, Instant};

use bollard::Docker;
use bollard::container::{AttachContainerResults, LogOutput};
use bollard::models::{
    ContainerCreateBody, HostConfig, HostConfigCgroupnsModeEnum, HostConfigLogConfig,
    ResourcesUlimits,
};
use bollard::query_parameters::{
    AttachContainerOptionsBuilder, CreateContainerOptions, InspectContainerOptions,
    RemoveContainerOptionsBuilder, StartContainerOptions, WaitContainerOptions,
};
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use sandbox_protocol::{FrameKind, Report};
use serde::Serialize;
use tokio::io::AsyncWriteExt;
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::{Instant as Clock, timeout, timeout_at};

use crate::frames::FrameReader;
use crate::settings::Limits;

/// Marks our containers with the name of the runner that made them, so it can find
/// its leftovers after a crash without touching those of another.
pub const LABEL: &str = "algod.sandbox";

/// A user that exists nowhere, inside or outside the container.
const USER: &str = "10001:10001";

/// Longest wait for one answer from Docker.
const DOCKER_TIMEOUT: Duration = Duration::from_secs(30);

/// Sandboxes get a small share of the processor when others want it. Docker's
/// default is 1024.
pub const LOW_PRIORITY: i64 = 128;

/// The platform failed, not the submission. It never costs an attempt (SUB-11).
#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("Docker: {0}")]
    Docker(#[from] bollard::errors::Error),
    #[error("Docker took too long to {0}")]
    Slow(&'static str),
    #[error("the launcher failed: {0}")]
    Launcher(String),
    #[error("the container broke the protocol: {0}")]
    Protocol(&'static str),
    #[error("the container ended without a report, exit code {0}")]
    NoReport(i64),
    #[error("lost contact with a container that is still running")]
    LostContact,
    #[error("this Docker can't run the sandbox safely: {0}")]
    Unsafe(String),
}

pub struct Spec<'a> {
    /// Name of this runner.
    pub instance: &'a str,
    pub image: &'a str,
    pub runtime: Option<&'a str>,
    /// Replaces the launcher. Only the suite uses it, to play a broken launcher.
    pub entrypoint: Option<Vec<String>>,
    pub args: Vec<String>,
    pub limits: &'a Limits,
    pub cpu_shares: i64,
    /// Our own list of allowed system calls, instead of Docker's.
    pub seccomp: Option<&'a str>,
    /// Size of an in-memory folder at `/work`, the only place a compiler can write.
    pub work_folder: Option<u64>,
}

impl Spec<'_> {
    pub fn body(&self) -> ContainerCreateBody {
        let ulimit = |name: &str, value: i64| ResourcesUlimits {
            name: Some(name.into()),
            soft: Some(value),
            hard: Some(value),
        };
        let mut security = vec!["no-new-privileges:true".to_owned()];
        security.extend(self.seccomp.map(|profile| format!("seccomp={profile}")));
        let memory = self.limits.memory as i64;
        ContainerCreateBody {
            image: Some(self.image.into()),
            entrypoint: self.entrypoint.clone(),
            cmd: Some(self.args.clone()),
            user: Some(USER.into()),
            open_stdin: Some(true),
            stdin_once: Some(true),
            attach_stdin: Some(true),
            attach_stdout: Some(true),
            attach_stderr: Some(true),
            network_disabled: Some(true),
            labels: Some(HashMap::from([(LABEL.into(), self.instance.into())])),
            host_config: Some(HostConfig {
                runtime: self.runtime.map(Into::into),
                network_mode: Some("none".into()),
                // Also leaves out /dev/shm, which is writable even when the rest
                // of the filesystem isn't.
                ipc_mode: Some("none".into()),
                cgroupns_mode: Some(HostConfigCgroupnsModeEnum::PRIVATE),
                readonly_rootfs: Some(true),
                cap_drop: Some(vec!["ALL".into()]),
                security_opt: Some(security),
                memory: Some(memory),
                // The same value as `memory` means no swap.
                memory_swap: Some(memory),
                nano_cpus: Some(1_000_000_000),
                cpu_shares: Some(self.cpu_shares),
                pids_limit: Some(self.limits.processes),
                // If the whole machine runs out of memory, sandboxes go first.
                oom_score_adj: Some(500),
                ulimits: Some(vec![
                    ulimit("core", 0),
                    ulimit("nofile", 64),
                    ulimit("stack", memory),
                    ulimit("memlock", 0),
                    ulimit("msgqueue", 0),
                ]),
                // Docker would otherwise write everything the program prints to
                // the server's disk.
                log_config: Some(HostConfigLogConfig {
                    typ: Some("none".into()),
                    config: None,
                }),
                tmpfs: self.work_folder.map(|size| {
                    HashMap::from([(
                        "/work".into(),
                        format!("rw,noexec,nosuid,nodev,size={size},nr_inodes=1024,mode=1777"),
                    )])
                }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }
}

/// What a container may send at most, as a whole.
pub struct Allowance {
    pub reports: usize,
    pub output: usize,
    pub artifact: usize,
    pub time: Duration,
}

/// One run of a program or of the compiler.
#[derive(Debug, Clone)]
pub struct Run {
    pub report: Report,
    pub stdout: Bytes,
    pub stderr: Bytes,
}

#[derive(Debug)]
pub enum End {
    /// Every expected report arrived.
    Complete,
    /// The container ended early.
    Died {
        out_of_memory: bool,
        exit_code: i64,
        /// What the launcher said before it gave up.
        fault: Option<String>,
    },
    /// The container didn't finish in time and was killed from outside.
    Deadline,
}

/// How long each step took, seen from outside.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Timing {
    pub create_ms: f64,
    pub start_ms: f64,
    pub talk_ms: f64,
}

#[derive(Debug)]
pub struct Conversation {
    pub runs: Vec<Run>,
    pub artifact: Bytes,
    pub end: End,
    pub timing: Timing,
    pub container: String,
}

/// Starts a container, sends it the messages and listens until it is done. The
/// slot is given back when the container is gone, which can be after the return.
pub async fn converse(
    docker: &Docker,
    slot: OwnedSemaphorePermit,
    spec: &Spec<'_>,
    messages: Vec<Bytes>,
    allowance: &Allowance,
) -> Result<Conversation, PlatformError> {
    let ms = |since: Instant| since.elapsed().as_secs_f64() * 1000.0;
    let mut timing = Timing::default();

    let step = Instant::now();
    let creation = {
        let (docker, body) = (docker.clone(), spec.body());
        // In a task of its own, so that it has an owner even if the caller gives up
        // halfway: Docker would create the container anyway.
        tokio::spawn(async move {
            let options = None::<CreateContainerOptions>;
            let id = docker.create_container(options, body).await?.id;
            Ok(Container::new(&docker, id, slot))
        })
    };
    let creation = async { creation.await.expect("creating a container doesn't panic") };
    let container = in_time("create a container", creation).await?;
    timing.create_ms = ms(step);

    let step = Instant::now();
    let options = AttachContainerOptionsBuilder::default()
        .stdin(true)
        .stdout(true)
        .stderr(true)
        .stream(true)
        .build();
    // Attached before it starts, so no output is lost.
    let attached = docker.attach_container(&container.id, Some(options));
    let AttachContainerResults { output, mut input } =
        in_time("attach to a container", attached).await?;
    let started = docker.start_container(&container.id, None::<StartContainerOptions>);
    in_time("start a container", started).await?;
    timing.start_ms = ms(step);

    let step = Instant::now();
    // Sent while listening: a program that prints before reading would otherwise
    // block both sides.
    let send = async {
        for message in messages {
            // Fails when the container ends early, which the listener notices.
            if input.write_all(&message).await.is_err() {
                break;
            }
        }
        let _ = input.flush().await;
        // Kept open: closing it could end the output too.
        std::future::pending::<Infallible>().await
    };
    let heard = tokio::select! {
        heard = listen(output, allowance) => heard,
        never = send => match never {},
    };
    timing.talk_ms = ms(step);

    let mut heard = heard?;
    let end = match heard.end {
        Heard::Complete => End::Complete,
        Heard::Deadline => End::Deadline,
        Heard::Silence => container.autopsy(heard.fault.take()).await?,
    };
    Ok(Conversation {
        runs: heard.runs,
        artifact: heard.artifact.freeze(),
        end,
        timing,
        container: container.id.clone(),
    })
}

async fn in_time<T>(
    what: &'static str,
    answer: impl Future<Output = Result<T, bollard::errors::Error>>,
) -> Result<T, PlatformError> {
    match timeout(DOCKER_TIMEOUT, answer).await {
        Ok(answer) => Ok(answer?),
        Err(_) => Err(PlatformError::Slow(what)),
    }
}

enum Heard {
    Complete,
    Deadline,
    Silence,
}

struct Listened {
    runs: Vec<Run>,
    artifact: BytesMut,
    fault: Option<String>,
    end: Heard,
}

async fn listen(
    mut output: impl StreamExt<Item = Result<LogOutput, bollard::errors::Error>> + Unpin,
    allowance: &Allowance,
) -> Result<Listened, PlatformError> {
    let deadline = Clock::now() + allowance.time;
    let mut frames = FrameReader::default();
    let mut heard = Listened {
        runs: Vec::new(),
        artifact: BytesMut::new(),
        fault: None,
        end: Heard::Complete,
    };
    let mut stdout = BytesMut::new();
    let mut stderr = BytesMut::new();
    while heard.runs.len() < allowance.reports {
        let piece = match timeout_at(deadline, output.next()).await {
            Err(_) => {
                heard.end = Heard::Deadline;
                return Ok(heard);
            }
            Ok(None) => {
                heard.end = Heard::Silence;
                return Ok(heard);
            }
            Ok(Some(piece)) => piece?,
        };
        // Only the launcher could write to the container's standard error, and it
        // doesn't.
        let LogOutput::StdOut { message } = piece else {
            continue;
        };
        frames.add(&message);
        while let Some((kind, content)) = frames.next().map_err(PlatformError::Protocol)? {
            match kind {
                FrameKind::Stdout => stdout.extend_from_slice(&content),
                FrameKind::Stderr => stderr.extend_from_slice(&content),
                FrameKind::Artifact => heard.artifact.extend_from_slice(&content),
                FrameKind::Report => {
                    let report = Report::decode(&content)
                        .ok_or(PlatformError::Protocol("malformed report"))?;
                    heard.runs.push(Run {
                        report,
                        stdout: std::mem::take(&mut stdout).freeze(),
                        stderr: std::mem::take(&mut stderr).freeze(),
                    });
                    if heard.runs.len() == allowance.reports {
                        break;
                    }
                }
                FrameKind::Fault => {
                    heard.fault = Some(crate::text::clean(&content));
                }
            }
            if stdout.len() + stderr.len() > allowance.output {
                return Err(PlatformError::Protocol("more output than allowed"));
            }
            if heard.artifact.len() > allowance.artifact {
                return Err(PlatformError::Protocol("a larger program than allowed"));
            }
        }
    }
    Ok(heard)
}

/// A container that is removed when dropped, whatever happened to it.
struct Container {
    docker: Docker,
    id: String,
    slot: Option<OwnedSemaphorePermit>,
}

impl Container {
    fn new(docker: &Docker, id: String, slot: OwnedSemaphorePermit) -> Self {
        Self {
            docker: docker.clone(),
            id,
            slot: Some(slot),
        }
    }

    /// Asks Docker why the container ended.
    async fn autopsy(&self, fault: Option<String>) -> Result<End, PlatformError> {
        // The output can end moments before Docker records the exit.
        let mut wait = self
            .docker
            .wait_container(&self.id, None::<WaitContainerOptions>);
        // An error here only means a non-zero exit code.
        let _ = timeout(DOCKER_TIMEOUT, wait.next()).await;
        let inspected = self
            .docker
            .inspect_container(&self.id, None::<InspectContainerOptions>);
        let state = in_time("describe a container", inspected).await?.state;
        let state = state.unwrap_or_default();
        if state.running != Some(false) {
            return Err(PlatformError::LostContact);
        }
        Ok(End::Died {
            out_of_memory: state.oom_killed.unwrap_or(false),
            exit_code: state.exit_code.unwrap_or(-1),
            fault,
        })
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        let docker = self.docker.clone();
        let id = std::mem::take(&mut self.id);
        let slot = self.slot.take();
        tokio::spawn(async move {
            remove(&docker, &id).await;
            drop(slot);
        });
    }
}

/// Kills and removes a container. What still fails is left for the next sweep.
pub async fn remove(docker: &Docker, id: &str) {
    for attempt in 1..=3 {
        let options = RemoveContainerOptionsBuilder::default()
            .force(true)
            .v(true)
            .build();
        match timeout(DOCKER_TIMEOUT, docker.remove_container(id, Some(options))).await {
            Ok(Ok(())) => return,
            Ok(Err(bollard::errors::Error::DockerResponseServerError {
                status_code: 404, ..
            })) => return,
            _ => tokio::time::sleep(Duration::from_millis(200 * attempt)).await,
        }
    }
    eprintln!("could not remove container {id}; the next sweep will retry");
}
