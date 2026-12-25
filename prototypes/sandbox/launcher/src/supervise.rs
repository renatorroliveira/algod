//! Runs one program under limits and passes its output on.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

use sandbox_protocol::{Ending, FrameKind, Report};

use crate::sys::{self, Command, Exit, Interest, Program, Spawned};

/// How often the processor time of a running program is checked.
const CPU_CHECK: Duration = Duration::from_millis(20);
const CHUNK: usize = 16 * 1024;
/// What a shell reports for a file it can't execute.
const REFUSED: u8 = 126;

pub struct Limits {
    pub cpu: Duration,
    pub wall: Duration,
    pub output_max: u64,
    /// Whether more output than allowed ends the program. The compiler may go on,
    /// because warnings don't make a program wrong; the rest is dropped.
    pub stop_on_output: bool,
}

/// Where the program's standard input comes from.
pub struct Input<'a> {
    pub source: &'a mut dyn Source,
    pub remaining: u64,
}

pub trait Source: Read + AsFd {}
impl<T: Read + AsFd> Source for T {}

/// Passes a frame to the runner.
pub type Sink<'a> = &'a mut dyn FnMut(FrameKind, &[u8]) -> io::Result<()>;

/// Runs a program until it ends or passes a limit, then ends everything it left
/// behind and consumes the rest of its input.
pub fn run(command: &Command, mut input: Input, limits: &Limits, send: Sink) -> io::Result<Report> {
    let (child_in, to_child) = sys::pipe()?;
    let (from_child_out, child_out) = sys::pipe()?;
    let (from_child_err, child_err) = sys::pipe()?;
    sys::set_nonblocking(&to_child)?;

    let memory = MemoryEvents::read();
    let group = GroupClock::start();
    let started = Instant::now();
    let main_pid = match sys::spawn(command, [&child_in, &child_out, &child_err])? {
        Spawned::Running(pid) => pid,
        Spawned::Refused(error) => {
            while reap_any(true)?.is_some() {}
            // Without a compiler in the image, no submission can be blamed.
            if let Program::Path(_) = command.program {
                return Err(error);
            }
            discard(&mut input)?;
            return Ok(Report {
                ending: Ending::Exited(REFUSED),
                cpu_us: 0,
                wall_us: 0,
                peak_kb: 0,
            });
        }
    };
    drop((child_in, child_out, child_err));

    let mut feed = Feed::new(to_child);
    let mut output = Output {
        streams: [
            Some((from_child_out, FrameKind::Stdout)),
            Some((from_child_err, FrameKind::Stderr)),
        ],
        left: limits.output_max,
        exceeded: false,
    };
    let mut cpu_total = Duration::ZERO;
    let mut exit = None;

    let stopped = loop {
        while let Some(ended) = reap_any(false)? {
            cpu_total += ended.cpu;
            if ended.pid == main_pid {
                exit = Some((ended.exit, ended.peak_kb));
            }
        }
        let wall = started.elapsed();
        if exit.is_some() {
            break None;
        }
        if output.exceeded && limits.stop_on_output {
            break Some(Ending::OutputLimit);
        }
        let main_cpu = cpu_total + sys::cpu_time(main_pid).unwrap_or_default();
        if main_cpu.max(group.elapsed()) > limits.cpu {
            break Some(Ending::CpuLimit);
        }
        if wall >= limits.wall {
            break Some(Ending::WallLimit);
        }

        let ready = {
            let [out, err] = &output.streams;
            fn reading(stream: &Option<(File, FrameKind)>) -> Option<Interest<'_>> {
                stream.as_ref().map(|(file, _)| Interest {
                    fd: file.as_fd(),
                    events: libc::POLLIN,
                })
            }
            sys::wait_ready(
                [
                    feed.wants_input(&input).then(|| Interest {
                        fd: input.source.as_fd(),
                        events: libc::POLLIN,
                    }),
                    feed.wants_output(),
                    reading(out),
                    reading(err),
                ],
                CPU_CHECK.min(limits.wall - wall),
            )?
        };
        if ready[0] {
            feed.fill(&mut input)?;
        }
        if ready[1] {
            feed.push();
        }
        feed.close_if_done(&input);
        output.pass_on(0, ready[2], send)?;
        output.pass_on(1, ready[3], send)?;
    };
    let wall = started.elapsed();

    // Whatever the program left running ends with it.
    sys::kill_everything_else();
    while let Some(ended) = reap_any(true)? {
        cpu_total += ended.cpu;
        if ended.pid == main_pid {
            exit = Some((ended.exit, ended.peak_kb));
        }
    }

    // Children whose parent chose to ignore them are missing from its total.
    cpu_total = cpu_total.max(group.elapsed());

    // With no process left, these reads end when the pipes are empty.
    if stopped.is_none() {
        output.pass_on_rest(send)?;
    }
    drop(output.streams);
    drop(feed);
    discard(&mut input)?;

    let (exit, peak_kb) = exit.unwrap_or((Exit::Signal(libc::SIGKILL as u8), 0));
    let evidence = Evidence {
        out_of_memory: memory.limit_was_hit()?,
        stopped,
        // Fast programs end between two checks.
        too_much_output: output.exceeded && limits.stop_on_output,
        too_much_cpu: cpu_total > limits.cpu,
        exit,
    };
    Ok(Report {
        ending: evidence.ending(),
        cpu_us: cpu_total.as_micros() as u64,
        wall_us: wall.as_micros() as u64,
        peak_kb,
    })
}

/// What is known about a run after it is over.
struct Evidence {
    out_of_memory: bool,
    /// The limit that made the launcher stop the program.
    stopped: Option<Ending>,
    too_much_output: bool,
    too_much_cpu: bool,
    exit: Exit,
}

impl Evidence {
    /// The cause goes before its effects: a program killed for its memory also ends
    /// by a signal.
    fn ending(&self) -> Ending {
        if self.out_of_memory {
            Ending::MemoryLimit
        } else if let Some(ending) = self.stopped {
            ending
        } else if self.too_much_output {
            Ending::OutputLimit
        } else if self.too_much_cpu {
            Ending::CpuLimit
        } else {
            match self.exit {
                Exit::Code(code) => Ending::Exited(code),
                Exit::Signal(signal) => Ending::Signaled(signal),
            }
        }
    }
}

fn reap_any(block: bool) -> io::Result<Option<sys::Ended>> {
    loop {
        match sys::reap(block) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.raw_os_error() == Some(libc::ECHILD) => return Ok(None),
            other => return other,
        }
    }
}

/// Reads and drops the input the program didn't take, so the next case starts at
/// the right place.
fn discard(input: &mut Input) -> io::Result<()> {
    let mut buffer = [0; CHUNK];
    while input.remaining > 0 {
        let want = input.remaining.min(CHUNK as u64) as usize;
        let count = input.source.read(&mut buffer[..want])?;
        if count == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        input.remaining -= count as u64;
    }
    Ok(())
}

/// Moves input to the program without ever waiting for it.
struct Feed {
    pipe: Option<File>,
    buffer: [u8; CHUNK],
    start: usize,
    end: usize,
}

impl Feed {
    fn new(pipe: File) -> Self {
        Self {
            pipe: Some(pipe),
            buffer: [0; CHUNK],
            start: 0,
            end: 0,
        }
    }

    fn is_empty(&self) -> bool {
        self.start == self.end
    }

    fn wants_input(&self, input: &Input) -> bool {
        self.pipe.is_some() && self.is_empty() && input.remaining > 0
    }

    fn wants_output(&self) -> Option<Interest<'_>> {
        let pipe = self.pipe.as_ref().filter(|_| !self.is_empty())?;
        Some(Interest {
            fd: pipe.as_fd(),
            events: libc::POLLOUT,
        })
    }

    fn fill(&mut self, input: &mut Input) -> io::Result<()> {
        let want = input.remaining.min(CHUNK as u64) as usize;
        let count = input.source.read(&mut self.buffer[..want])?;
        if count == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        input.remaining -= count as u64;
        (self.start, self.end) = (0, count);
        Ok(())
    }

    fn push(&mut self) {
        let Some(pipe) = &mut self.pipe else { return };
        match pipe.write(&self.buffer[self.start..self.end]) {
            Ok(count) => self.start += count,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) => {}
            // The program closed its input. It doesn't have to read it.
            Err(_) => self.pipe = None,
        }
    }

    /// Lets the program see the end of its input.
    fn close_if_done(&mut self, input: &Input) {
        if self.is_empty() && input.remaining == 0 {
            self.pipe = None;
        }
    }
}

struct Output {
    streams: [Option<(File, FrameKind)>; 2],
    left: u64,
    exceeded: bool,
}

impl Output {
    fn pass_on(&mut self, index: usize, ready: bool, send: Sink) -> io::Result<()> {
        if !ready {
            return Ok(());
        }
        let Some((file, kind)) = &mut self.streams[index] else {
            return Ok(());
        };
        let mut buffer = [0; CHUNK];
        let count = match file.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => return Ok(()),
            other => other?,
        };
        if count == 0 {
            self.streams[index] = None;
            return Ok(());
        }
        let allowed = self.left.min(count as u64);
        self.left -= allowed;
        self.exceeded |= allowed < count as u64;
        if allowed == 0 {
            return Ok(());
        }
        send(*kind, &buffer[..allowed as usize])
    }

    fn pass_on_rest(&mut self, send: Sink) -> io::Result<()> {
        for index in 0..self.streams.len() {
            while self.streams[index].is_some() {
                self.pass_on(index, true, send)?;
            }
        }
        Ok(())
    }
}

/// Processor time of everything in this container except the launcher. Without it,
/// a program could hide its work in child processes until the end. Stays at zero on
/// runtimes that don't provide it, where the time limit falls back to the first
/// process and the real-time limit.
struct GroupClock(Option<Duration>);

impl GroupClock {
    fn start() -> Self {
        Self(Self::read())
    }

    fn read() -> Option<Duration> {
        let text = std::fs::read_to_string("/sys/fs/cgroup/cpu.stat").ok()?;
        let total = text
            .lines()
            .find_map(|line| line.strip_prefix("usage_usec ")?.parse().ok())?;
        Some(Duration::from_micros(total).saturating_sub(sys::own_cpu_time()))
    }

    fn elapsed(&self) -> Duration {
        match (self.0, Self::read()) {
            (Some(start), Some(now)) => now.saturating_sub(start),
            _ => Duration::ZERO,
        }
    }
}

/// The kernel's counters of memory shortages in this container. gVisor doesn't
/// provide them, but there a shortage ends the whole container and Docker knows why.
struct MemoryEvents(Option<(u64, u64)>);

impl MemoryEvents {
    fn read() -> Self {
        let read = || {
            let text = std::fs::read_to_string("/sys/fs/cgroup/memory.events").ok()?;
            let value = |name: &str| {
                text.lines()
                    .find_map(|line| line.strip_prefix(name)?.strip_prefix(' ')?.parse().ok())
            };
            Some((value("oom")?, value("oom_kill")?))
        };
        Self(read())
    }

    /// Whether the kernel killed something since the first reading because this
    /// container reached its own limit. An error means the whole machine ran out
    /// of memory instead, which isn't the program's fault.
    fn limit_was_hit(&self) -> io::Result<bool> {
        let (Some((oom, kills)), Some((oom_now, kills_now))) = (self.0, Self::read().0) else {
            return Ok(false);
        };
        if kills_now == kills {
            Ok(false)
        } else if oom_now == oom {
            Err(io::Error::other("the machine ran out of memory"))
        } else {
            Ok(true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NORMAL: Evidence = Evidence {
        out_of_memory: false,
        stopped: None,
        too_much_output: false,
        too_much_cpu: false,
        exit: Exit::Code(0),
    };

    #[test]
    fn a_program_that_ends_by_itself_keeps_its_exit() {
        assert_eq!(NORMAL.ending(), Ending::Exited(0));
        let crash = Evidence {
            exit: Exit::Signal(11),
            ..NORMAL
        };
        assert_eq!(crash.ending(), Ending::Signaled(11));
    }

    #[test]
    fn a_limit_goes_before_the_exit() {
        let stopped = Evidence {
            stopped: Some(Ending::WallLimit),
            exit: Exit::Signal(9),
            ..NORMAL
        };
        assert_eq!(stopped.ending(), Ending::WallLimit);
        let cpu = Evidence {
            too_much_cpu: true,
            ..NORMAL
        };
        assert_eq!(cpu.ending(), Ending::CpuLimit);
        let output = Evidence {
            too_much_output: true,
            ..cpu
        };
        assert_eq!(output.ending(), Ending::OutputLimit);
    }

    #[test]
    fn memory_goes_before_every_other_limit() {
        let memory = Evidence {
            out_of_memory: true,
            stopped: Some(Ending::CpuLimit),
            too_much_output: true,
            too_much_cpu: true,
            exit: Exit::Signal(9),
        };
        assert_eq!(memory.ending(), Ending::MemoryLimit);
    }
}
