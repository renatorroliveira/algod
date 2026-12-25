//! Receives a job, runs it and reports.

use std::ffi::{CString, c_int};
use std::fs::File;
use std::io::{self, Read, Write};
use std::mem::ManuallyDrop;
use std::os::fd::FromRawFd;
use std::time::Duration;

use sandbox_protocol::{Ending, FrameKind, JobHeader, JobKind, Report};

use crate::supervise::{self, Input, Limits};
use crate::sys::{self, Command, Program};

/// Time to receive the header. After that, the job has its own deadline.
const FIRST_DEADLINE: Duration = Duration::from_secs(30);

const SOURCE: &str = "/work/main.cpp";
const ARTIFACT: &std::ffi::CStr = c"/work/program";

pub fn serve(args: &[CString]) -> io::Result<()> {
    sys::hide_from_other_processes()?;
    sys::install_signals(FIRST_DEADLINE)?;

    // Unbuffered, because the program's input is passed on from here.
    let mut stdin = standard_stream(0);
    let mut header = [0; JobHeader::LEN];
    stdin.read_exact(&mut header)?;
    let header = JobHeader::decode(&header).ok_or_else(|| io::Error::other("unknown job"))?;
    sys::install_signals(Duration::from_millis(header.deadline_ms.into()))?;

    match header.kind {
        JobKind::Compile => compile(&header, &mut stdin, args),
        JobKind::Run => run(&header, &mut stdin),
    }
}

pub fn send_fault(error: &io::Error) -> io::Result<()> {
    send(FrameKind::Fault, error.to_string().as_bytes())
}

fn compile(header: &JobHeader, stdin: &mut File, args: &[CString]) -> io::Result<()> {
    let compiler = args
        .first()
        .ok_or_else(|| io::Error::other("no compiler given"))?;
    receive(stdin, header.payload_len, &mut File::create(SOURCE)?)?;
    let env = [
        c"PATH=/usr/local/bin:/usr/bin:/bin",
        c"TMPDIR=/work",
        c"LC_ALL=C.UTF-8",
    ]
    .map(CString::from);
    let command = Command {
        program: Program::Path(compiler),
        args,
        env: &env,
    };
    let mut report = supervise::run(&command, no_input(stdin), &limits(header), &mut send)?;
    if report.ending == Ending::Exited(0) && !send_artifact(header.artifact_max)? {
        report.ending = Ending::OutputLimit;
    }
    send_report(&report)
}

fn run(header: &JobHeader, stdin: &mut File) -> io::Result<()> {
    let mut program = sys::memory_file()?;
    receive(stdin, header.payload_len, &mut program)?;
    sys::seal(&program)?;
    let command = Command {
        program: Program::Memory(&program),
        args: &[CString::from(c"program")],
        env: &[],
    };
    for _ in 0..header.cases {
        let mut length = [0; 4];
        stdin.read_exact(&mut length)?;
        let input = Input {
            source: stdin,
            remaining: u32::from_le_bytes(length).into(),
        };
        let report = supervise::run(&command, input, &limits(header), &mut send)?;
        send_report(&report)?;
    }
    Ok(())
}

fn limits(header: &JobHeader) -> Limits {
    Limits {
        cpu: Duration::from_millis(header.cpu_ms.into()),
        wall: Duration::from_millis(header.wall_ms.into()),
        output_max: header.output_max.into(),
        stop_on_output: header.kind == JobKind::Run,
    }
}

fn no_input(stdin: &mut File) -> Input<'_> {
    Input {
        source: stdin,
        remaining: 0,
    }
}

fn receive(from: &mut File, length: u32, to: &mut File) -> io::Result<()> {
    if io::copy(&mut from.take(length.into()), to)? == u64::from(length) {
        Ok(())
    } else {
        Err(io::ErrorKind::UnexpectedEof.into())
    }
}

/// Sends the compiled program. Returns false if it is larger than allowed.
fn send_artifact(max: u32) -> io::Result<bool> {
    let mut file = sys::open_untrusted(ARTIFACT)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::other(
            "the compiler didn't create a regular file",
        ));
    }
    if metadata.len() > max.into() {
        return Ok(false);
    }
    let mut buffer = [0; 32 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            return Ok(true);
        }
        send(FrameKind::Artifact, &buffer[..count])?;
    }
}

fn send_report(report: &Report) -> io::Result<()> {
    send(FrameKind::Report, &report.encode())
}

fn send(kind: FrameKind, content: &[u8]) -> io::Result<()> {
    let mut stdout = standard_stream(1);
    let mut start = [kind as u8, 0, 0, 0, 0];
    start[1..].copy_from_slice(&(content.len() as u32).to_le_bytes());
    stdout.write_all(&start)?;
    stdout.write_all(content)
}

/// One of this process's own standard streams, without the buffering of the
/// standard library.
fn standard_stream(fd: c_int) -> ManuallyDrop<File> {
    // SAFETY: the container starts with these streams open, nothing closes them,
    // and `ManuallyDrop` keeps this handle from doing it.
    ManuallyDrop::new(unsafe { File::from_raw_fd(fd) })
}
