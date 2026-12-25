//! The few system calls the launcher needs, behind safe functions.

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use libc::{c_int, pid_t};

fn check(result: c_int) -> io::Result<c_int> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result)
    }
}

/// Stops other processes of the same user from reading this one's memory or
/// opening its file descriptors.
pub fn hide_from_other_processes() -> io::Result<()> {
    // SAFETY: plain system call with integer arguments.
    check(unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0 as libc::c_ulong) }).map(drop)
}

extern "C" fn on_child(_: c_int) {}

/// When the container must end, in milliseconds of the monotonic clock.
static DEADLINE: AtomicU64 = AtomicU64::new(u64::MAX);

fn now_ms() -> u64 {
    // SAFETY: `time` is a plain structure the kernel fills in. The function is
    // allowed inside a signal handler.
    unsafe {
        let mut time: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time);
        time.tv_sec as u64 * 1000 + time.tv_nsec as u64 / 1_000_000
    }
}

extern "C" fn on_deadline(_: c_int) {
    // The program can send this signal too, so only the clock counts.
    if now_ms() >= DEADLINE.load(Ordering::Relaxed) {
        // SAFETY: `_exit` is allowed inside a signal handler.
        unsafe { libc::_exit(71) }
    }
}

/// Lets [`wait_ready`] wake up when a child ends, and ends this process, and so
/// the whole container, after `deadline` whatever it is doing at that moment.
pub fn install_signals(deadline: Duration) -> io::Result<()> {
    // SAFETY: the structures are initialized before use, and both handlers only
    // do things allowed inside a signal handler.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        libc::sigemptyset(&mut action.sa_mask);
        // The kernel only delivers a signal to the first process of a container if
        // it has a handler for it. The standard library brings some, such as the
        // one for segmentation faults, that would let the program end this process.
        action.sa_sigaction = libc::SIG_DFL;
        for signal in 1..=libc::SIGRTMAX() {
            // Writing to a closed pipe must stay an error instead of a signal.
            if signal != libc::SIGPIPE {
                // Fails for the few signals nobody can handle.
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
        }
        // A signal from the program must not make a read or a write fail.
        action.sa_flags = libc::SA_RESTART;
        action.sa_sigaction = on_child as *const () as usize;
        check(libc::sigaction(
            libc::SIGCHLD,
            &action,
            std::ptr::null_mut(),
        ))?;
        action.sa_sigaction = on_deadline as *const () as usize;
        check(libc::sigaction(
            libc::SIGALRM,
            &action,
            std::ptr::null_mut(),
        ))?;

        let mut blocked: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut blocked);
        libc::sigaddset(&mut blocked, libc::SIGCHLD);
        check(libc::sigprocmask(
            libc::SIG_BLOCK,
            &blocked,
            std::ptr::null_mut(),
        ))?;
        DEADLINE.store(
            now_ms().saturating_add(deadline.as_millis() as u64),
            Ordering::Relaxed,
        );
        // Rounded up, so that the clock has passed the deadline when it rings.
        let seconds = deadline.as_secs().saturating_add(1);
        libc::alarm(seconds.min(u64::from(u32::MAX)) as u32);
    }
    Ok(())
}

/// A pipe that programs started later don't inherit: (read end, write end).
pub fn pipe() -> io::Result<(File, File)> {
    let mut fds = [0; 2];
    // SAFETY: `fds` has room for the two descriptors, which are new and owned here.
    unsafe {
        check(libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC))?;
        Ok((File::from_raw_fd(fds[0]), File::from_raw_fd(fds[1])))
    }
}

pub fn set_nonblocking(file: &File) -> io::Result<()> {
    // SAFETY: the descriptor is open for as long as `file` lives.
    unsafe {
        let flags = check(libc::fcntl(file.as_raw_fd(), libc::F_GETFL))?;
        check(libc::fcntl(
            file.as_raw_fd(),
            libc::F_SETFL,
            flags | libc::O_NONBLOCK,
        ))?;
    }
    Ok(())
}

/// An executable file that exists only in memory. After [`seal`] nobody can
/// change it, including the program running from it.
pub fn memory_file() -> io::Result<File> {
    // Not in every C library yet. Kernels before 6.3 refuse it, hence the retry.
    const MFD_EXEC: libc::c_uint = 0x10;
    let flags = libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING;
    // SAFETY: the name is a valid C string and the new descriptor is owned here.
    unsafe {
        let mut fd = libc::memfd_create(c"program".as_ptr(), flags | MFD_EXEC);
        if fd < 0 && io::Error::last_os_error().raw_os_error() == Some(libc::EINVAL) {
            fd = libc::memfd_create(c"program".as_ptr(), flags);
        }
        Ok(File::from_raw_fd(check(fd)?))
    }
}

pub fn seal(file: &File) -> io::Result<()> {
    let seals = libc::F_SEAL_SEAL | libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_WRITE;
    // SAFETY: the descriptor is open for as long as `file` lives.
    check(unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, seals) }).map(drop)
}

pub enum Program<'a> {
    /// A program held in memory.
    Memory(&'a File),
    /// A program of the image, by absolute path.
    Path(&'a CStr),
}

pub struct Command<'a> {
    pub program: Program<'a>,
    pub args: &'a [CString],
    pub env: &'a [CString],
}

pub enum Spawned {
    Running(pid_t),
    /// The kernel doesn't accept the program. Its author can cause this, for
    /// example by asking for a loader that doesn't exist.
    Refused(io::Error),
}

/// Starts a program with the given standard streams.
pub fn spawn(command: &Command, streams: [&File; 3]) -> io::Result<Spawned> {
    // Everything that allocates happens before the fork.
    let pointers = |list: &[CString]| -> Vec<*const libc::c_char> {
        list.iter()
            .map(|item| item.as_ptr())
            .chain([std::ptr::null()])
            .collect()
    };
    let args = pointers(command.args);
    let env = pointers(command.env);
    let (dir, path, flags) = match command.program {
        Program::Memory(file) => (file.as_raw_fd(), c"", libc::AT_EMPTY_PATH),
        Program::Path(path) => (libc::AT_FDCWD, path, 0),
    };
    let fds = streams.map(|file| file.as_raw_fd());
    // Closes by itself when the program starts. Anything in it is an error.
    let (mut problem, problem_end) = pipe()?;

    // SAFETY: this process has one thread, so the child may use the C library
    // freely. It only sets itself up and executes the program, and all pointers
    // stay valid because nothing is freed before that.
    unsafe {
        let pid = check(libc::fork())?;
        if pid != 0 {
            drop(problem_end);
            let mut code = [0; 4];
            return match problem.read_exact(&mut code) {
                Ok(()) => {
                    let error = io::Error::from_raw_os_error(i32::from_ne_bytes(code));
                    Ok(Spawned::Refused(error))
                }
                Err(_) => Ok(Spawned::Running(pid)),
            };
        }
        prepare_child(fds);
        libc::syscall(
            libc::SYS_execveat,
            dir,
            path.as_ptr(),
            args.as_ptr(),
            env.as_ptr(),
            flags,
        );
        let code = io::Error::last_os_error().raw_os_error().unwrap_or(0);
        let code = code.to_ne_bytes();
        libc::write(problem_end.as_raw_fd(), code.as_ptr().cast(), code.len());
        libc::_exit(126)
    }
}

/// SAFETY: call only in a new child process, before executing a program.
unsafe fn prepare_child(fds: [RawFd; 3]) {
    // SAFETY: plain system calls. A failure here is not worth reporting: each of
    // these is a second barrier, except the streams, whose absence the program
    // itself would notice.
    unsafe {
        libc::setsid();
        for (target, fd) in fds.into_iter().enumerate() {
            libc::dup2(fd, target as c_int);
        }
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = libc::SIG_DFL;
        libc::sigaction(libc::SIGPIPE, &action, std::ptr::null_mut());
        libc::sigaction(libc::SIGCHLD, &action, std::ptr::null_mut());
        libc::sigaction(libc::SIGALRM, &action, std::ptr::null_mut());
        let mut none: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut none);
        libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());

        // When memory runs out, the kernel should pick the program, not the
        // launcher. The file is only writable by a process that isn't hidden.
        libc::prctl(libc::PR_SET_DUMPABLE, 1 as libc::c_ulong);
        let fd = libc::open(
            c"/proc/self/oom_score_adj".as_ptr(),
            libc::O_WRONLY | libc::O_CLOEXEC,
        );
        if fd >= 0 {
            libc::write(fd, c"1000".as_ptr().cast(), 4);
            libc::close(fd);
        }
    }
}

pub struct Ended {
    pub pid: pid_t,
    pub exit: Exit,
    pub cpu: Duration,
    pub peak_kb: u64,
}

#[derive(Clone, Copy)]
pub enum Exit {
    Code(u8),
    Signal(u8),
}

/// Processor time this process used so far.
pub fn own_cpu_time() -> Duration {
    // SAFETY: `usage` is a plain structure the kernel fills in.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        usage
    };
    duration(usage.ru_utime) + duration(usage.ru_stime)
}

fn duration(value: libc::timeval) -> Duration {
    Duration::from_secs(value.tv_sec.max(0) as u64)
        + Duration::from_micros(value.tv_usec.max(0) as u64)
}

/// Collects one ended child. With `block`, waits for one. `Ok(None)` means none
/// has ended yet, and an `ECHILD` error that there are no children.
pub fn reap(block: bool) -> io::Result<Option<Ended>> {
    let mut status = 0;
    // SAFETY: `usage` is a plain structure the kernel fills in.
    let (pid, usage) = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        let flags = if block { 0 } else { libc::WNOHANG };
        let pid = check(libc::wait4(-1, &mut status, flags, &mut usage))?;
        (pid, usage)
    };
    if pid == 0 {
        return Ok(None);
    }
    Ok(Some(Ended {
        pid,
        exit: if libc::WIFSIGNALED(status) {
            Exit::Signal(libc::WTERMSIG(status) as u8)
        } else {
            Exit::Code(libc::WEXITSTATUS(status) as u8)
        },
        cpu: duration(usage.ru_utime) + duration(usage.ru_stime),
        peak_kb: usage.ru_maxrss.max(0) as u64,
    }))
}

/// Ends every other process in the container.
pub fn kill_everything_else() {
    // SAFETY: plain system call. The first process of a container is not affected
    // by its own signal, and `main` refuses to run as anything else.
    unsafe { libc::kill(-1, libc::SIGKILL) };
}

/// Processor time used so far by a process, with all its threads.
pub fn cpu_time(pid: pid_t) -> Option<Duration> {
    // How the kernel encodes "the scheduler clock of this process".
    let clock = ((!pid) << 3) | 2;
    // SAFETY: `time` is a plain structure the kernel fills in.
    unsafe {
        let mut time: libc::timespec = std::mem::zeroed();
        (libc::clock_gettime(clock, &mut time) == 0)
            .then(|| Duration::new(time.tv_sec.max(0) as u64, time.tv_nsec.max(0) as u32))
    }
}

pub struct Interest<'a> {
    pub fd: BorrowedFd<'a>,
    pub events: i16,
}

/// Waits until a descriptor is ready, a child ends or `timeout` passes. Returns
/// one flag for each descriptor.
pub fn wait_ready<const N: usize>(
    interests: [Option<Interest>; N],
    timeout: Duration,
) -> io::Result<[bool; N]> {
    // The kernel skips negative descriptors.
    let mut fds = interests.map(|interest| match interest {
        Some(interest) => libc::pollfd {
            fd: interest.fd.as_raw_fd(),
            events: interest.events,
            revents: 0,
        },
        None => libc::pollfd {
            fd: -1,
            events: 0,
            revents: 0,
        },
    });
    let timeout = libc::timespec {
        tv_sec: timeout.as_secs() as libc::time_t,
        tv_nsec: timeout.subsec_nanos().into(),
    };
    // SAFETY: `fds` holds N entries. The empty mask lets the end of a child
    // interrupt the wait, and only the wait.
    let result = unsafe {
        let mut none: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut none);
        libc::ppoll(fds.as_mut_ptr(), N as libc::nfds_t, &timeout, &none)
    };
    match check(result) {
        Ok(_) => Ok(fds.map(|fd| fd.revents != 0)),
        Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok([false; N]),
        Err(error) => Err(error),
    }
}

/// Opens a file the compiler was asked to create. Refuses links, and doesn't wait
/// if the path is a pipe or a device.
pub fn open_untrusted(path: &CStr) -> io::Result<File> {
    let flags = libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK;
    // SAFETY: the path is a valid C string and the new descriptor is owned here.
    unsafe {
        let fd = check(libc::open(path.as_ptr(), flags))?;
        Ok(File::from(OwnedFd::from_raw_fd(fd)))
    }
}
