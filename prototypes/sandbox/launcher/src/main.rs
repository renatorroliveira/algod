//! First process of every sandbox container.
//!
//! It receives a job on standard input, runs the program (or the compiler) under
//! limits, and reports on standard output. It shares a user with the hostile
//! program, so it hides its own memory and file descriptors from it. If the
//! program still takes it over, all it gains is forging its own results: nothing
//! outside the container trusts what comes out.

mod job;
mod supervise;
mod sys;

use std::ffi::CString;
use std::os::unix::ffi::OsStringExt;
use std::process::ExitCode;

fn main() -> ExitCode {
    // Killing "every process" is how a case is cleaned up. Outside a container of
    // its own, that would reach every process of the user.
    if std::process::id() != 1 {
        eprintln!("the launcher only runs as the first process of a container");
        return ExitCode::from(64);
    }
    let args: Vec<CString> = std::env::args_os()
        .skip(1)
        .filter_map(|arg| CString::new(arg.into_vec()).ok())
        .collect();
    match job::serve(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // If the runner is gone there is nobody left to tell.
            let _ = job::send_fault(&error);
            ExitCode::from(70)
        }
    }
}
