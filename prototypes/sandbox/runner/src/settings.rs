//! Limits and choices an installation can change.

use std::time::Duration;

const MIB: u64 = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Limits {
    pub cpu: Duration,
    /// Real time, for programs that wait instead of working. Longer than `cpu`
    /// because a busy server makes programs wait for their turn.
    pub wall: Duration,
    /// Memory of the whole container, without swap.
    pub memory: u64,
    pub processes: i64,
    /// Standard output plus standard error.
    pub output: u32,
}

#[derive(Debug, Clone)]
pub struct Settings {
    /// Name of this runner, different from any other on the same Docker.
    pub instance: String,
    pub compile_image: String,
    pub run_image: String,
    /// Docker runtime, such as `runsc` for gVisor. The default one if absent.
    pub runtime: Option<String>,
    /// Whether programs run under our own list of allowed system calls instead of
    /// Docker's.
    pub strict_seccomp: bool,
    /// Whether all cases of a submission share one container.
    pub share_container: bool,
    /// Containers running at the same time.
    pub slots: usize,
    pub compile: Limits,
    pub run: Limits,
    /// Longest source code.
    pub source_max: usize,
    /// Largest compiled program.
    pub program_max: u32,
    /// In-memory folder of the compile container.
    pub work_folder: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            instance: "prototype".into(),
            compile_image: "algod-proto-cpp-compile".into(),
            run_image: "algod-proto-cpp-run".into(),
            runtime: None,
            strict_seccomp: true,
            share_container: false,
            slots: std::thread::available_parallelism().map_or(2, |n| n.get()),
            compile: Limits {
                cpu: Duration::from_secs(10),
                wall: Duration::from_secs(30),
                memory: 512 * MIB,
                processes: 32,
                output: 64 * 1024,
            },
            run: Limits {
                cpu: Duration::from_secs(2),
                wall: Duration::from_secs(6),
                memory: 256 * MIB,
                processes: 32,
                output: MIB as u32,
            },
            source_max: 256 * 1024,
            program_max: 16 * MIB as u32,
            work_folder: 64 * MIB,
        }
    }
}
