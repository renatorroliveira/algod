//! Messages between the runner, outside the container, and the launcher, inside it.
//!
//! Both directions are length-prefixed, so neither side depends on closing a
//! stream to say it is done. No files, archives or paths ever cross the boundary.
//!
//! Runner to launcher, on the container's standard input:
//! a [`JobHeader`], the payload, then for each case a `u32` length and its input.
//!
//! Launcher to runner, on the container's standard output:
//! frames of one kind byte, a `u32` length and the content.
//!
//! The runner must treat every frame as hostile: whoever breaks the launcher can
//! forge them.

/// Longest content of one frame.
pub const MAX_FRAME: usize = 64 * 1024;

const MAGIC: u32 = u32::from_le_bytes(*b"ALG1");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    /// The payload is source code. The launcher runs the compiler given in its
    /// arguments and returns the program as [`FrameKind::Artifact`] frames.
    Compile,
    /// The payload is a program. The launcher runs it once for each case.
    Run,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobHeader {
    pub kind: JobKind,
    pub payload_len: u32,
    pub cases: u32,
    /// Processor time allowed for each case.
    pub cpu_ms: u32,
    /// Real time allowed for each case.
    pub wall_ms: u32,
    /// Standard output plus standard error allowed for each case.
    pub output_max: u32,
    /// Largest program a compile job may return.
    pub artifact_max: u32,
    /// Real time after which the launcher ends the container by itself, even if
    /// the runner is gone.
    pub deadline_ms: u32,
}

impl JobHeader {
    pub const LEN: usize = 36;

    pub fn encode(&self) -> [u8; Self::LEN] {
        let kind = match self.kind {
            JobKind::Compile => 0,
            JobKind::Run => 1,
        };
        let fields = [
            MAGIC,
            kind,
            self.payload_len,
            self.cases,
            self.cpu_ms,
            self.wall_ms,
            self.output_max,
            self.artifact_max,
            self.deadline_ms,
        ];
        let mut out = [0; Self::LEN];
        for (slot, field) in out.as_chunks_mut().0.iter_mut().zip(fields) {
            *slot = field.to_le_bytes();
        }
        out
    }

    pub fn decode(bytes: &[u8; Self::LEN]) -> Option<Self> {
        let field = |i: usize| {
            let at = i * 4;
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        if field(0) != MAGIC {
            return None;
        }
        Some(Self {
            kind: match field(1) {
                0 => JobKind::Compile,
                1 => JobKind::Run,
                _ => return None,
            },
            payload_len: field(2),
            cases: field(3),
            cpu_ms: field(4),
            wall_ms: field(5),
            output_max: field(6),
            artifact_max: field(7),
            deadline_ms: field(8),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FrameKind {
    Stdout = 1,
    Stderr = 2,
    Artifact = 3,
    Report = 4,
    /// The launcher itself failed. The content is a message for the log.
    Fault = 5,
}

impl FrameKind {
    pub fn from_byte(byte: u8) -> Option<Self> {
        Some(match byte {
            1 => Self::Stdout,
            2 => Self::Stderr,
            3 => Self::Artifact,
            4 => Self::Report,
            5 => Self::Fault,
            _ => return None,
        })
    }
}

/// How one run of a program, or of the compiler, ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    Exited(u8),
    Signaled(u8),
    CpuLimit,
    WallLimit,
    MemoryLimit,
    OutputLimit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub ending: Ending,
    /// Processor time of the program and everything it started.
    pub cpu_us: u64,
    pub wall_us: u64,
    /// Largest memory in use by a single process.
    pub peak_kb: u64,
}

impl Report {
    pub const LEN: usize = 26;

    pub fn encode(&self) -> [u8; Self::LEN] {
        let (kind, value) = match self.ending {
            Ending::Exited(code) => (0, code),
            Ending::Signaled(signal) => (1, signal),
            Ending::CpuLimit => (2, 0),
            Ending::WallLimit => (3, 0),
            Ending::MemoryLimit => (4, 0),
            Ending::OutputLimit => (5, 0),
        };
        let mut out = [0; Self::LEN];
        out[0] = kind;
        out[1] = value;
        let fields = [self.cpu_us, self.wall_us, self.peak_kb];
        for (slot, field) in out[2..].as_chunks_mut().0.iter_mut().zip(fields) {
            *slot = field.to_le_bytes();
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; Self::LEN] = bytes.try_into().ok()?;
        let field = |i: usize| {
            let mut raw = [0; 8];
            raw.copy_from_slice(&bytes[2 + i * 8..10 + i * 8]);
            u64::from_le_bytes(raw)
        };
        Some(Self {
            ending: match bytes[0] {
                0 => Ending::Exited(bytes[1]),
                1 => Ending::Signaled(bytes[1]),
                2 => Ending::CpuLimit,
                3 => Ending::WallLimit,
                4 => Ending::MemoryLimit,
                5 => Ending::OutputLimit,
                _ => return None,
            },
            cpu_us: field(0),
            wall_us: field(1),
            peak_kb: field(2),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_survives_the_trip() {
        let header = JobHeader {
            kind: JobKind::Run,
            payload_len: 1,
            cases: 2,
            cpu_ms: 3,
            wall_ms: 4,
            output_max: 5,
            artifact_max: 6,
            deadline_ms: u32::MAX,
        };
        assert_eq!(JobHeader::decode(&header.encode()), Some(header));
    }

    #[test]
    fn header_without_the_magic_number_is_refused() {
        assert_eq!(JobHeader::decode(&[0; JobHeader::LEN]), None);
    }

    #[test]
    fn report_survives_the_trip() {
        for ending in [
            Ending::Exited(137),
            Ending::Signaled(11),
            Ending::CpuLimit,
            Ending::WallLimit,
            Ending::MemoryLimit,
            Ending::OutputLimit,
        ] {
            let report = Report {
                ending,
                cpu_us: 1,
                wall_us: u64::MAX,
                peak_kb: 3,
            };
            assert_eq!(Report::decode(&report.encode()), Some(report));
        }
    }

    #[test]
    fn malformed_reports_are_refused() {
        assert_eq!(Report::decode(&[]), None);
        assert_eq!(Report::decode(&[9; Report::LEN]), None);
        assert_eq!(Report::decode(&[0; Report::LEN + 1]), None);
    }
}
