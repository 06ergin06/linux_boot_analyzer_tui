//! Child processes with a deadline so a stuck command cannot freeze the UI.

use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn setsid() -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
}

const SIGINT: i32 = 2;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    TimedOut,
}

pub fn output(command: Command, input: Option<&str>, timeout: Duration) -> Result<Output, Error> {
    run(command, input, timeout, None)
}

pub fn output_detached(
    mut command: Command,
    input: Option<&str>,
    timeout: Duration,
    cancel_on: impl FnMut(u32) -> bool,
) -> Result<Output, Error> {
    // PAM messages follow /dev/tty when the caller has one; a new session
    // keeps them off the TUI and leaves the pipes as the only output.
    // SAFETY: pre_exec runs after fork before exec; setsid is async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            if setsid() == -1 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    let mut cancel_on = cancel_on;
    run(command, input, timeout, Some(&mut cancel_on))
}

fn run(
    mut command: Command,
    input: Option<&str>,
    timeout: Duration,
    mut cancel_on: Option<&mut dyn FnMut(u32) -> bool>,
) -> Result<Output, Error> {
    command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = command.spawn().map_err(Error::Io)?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_reader = thread::spawn(move || read_pipe(stdout));
    let stderr_reader = thread::spawn(move || read_pipe(stderr));

    if let Some(text) = input
        && let Some(mut stdin) = stdin
        && let Err(err) = stdin.write_all(text.as_bytes())
        && err.kind() != ErrorKind::BrokenPipe
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Error::Io(err));
    }

    let deadline = Instant::now() + timeout;
    let mut cancelled = false;
    let status = loop {
        if !cancelled
            && let Some(cancel) = cancel_on.as_deref_mut()
            && cancel(child.id())
        {
            // SAFETY: kill is a plain libc call on our own child pid.
            unsafe {
                kill(child.id() as i32, SIGINT);
            }
            cancelled = true;
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::TimedOut);
            }
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Io(err));
            }
        }
    };

    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

fn read_pipe<R: Read>(pipe: Option<R>) -> Vec<u8> {
    let mut buffer = Vec::new();
    if let Some(mut pipe) = pipe {
        let _ = pipe.read_to_end(&mut buffer);
    }
    buffer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_stdout_and_passes_stdin() {
        let mut command = Command::new("sh");
        command.args(["-c", "printf 'got:%s' \"$(cat)\""]);

        let output = output(command, Some("secret\n"), Duration::from_secs(2))
            .expect("command should finish");
        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout), "got:secret");
    }

    #[test]
    fn commands_that_outlive_their_deadline_are_killed() {
        let mut command = Command::new("sleep");
        command.arg("5");
        let started = Instant::now();

        let error =
            output(command, None, Duration::from_millis(50)).expect_err("sleep must time out");

        assert!(matches!(error, Error::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn cancels_a_detached_command_when_requested() {
        let mut command = Command::new("sh");
        command.args([
            "-c",
            "trap 'exit 42' INT; echo 'Place your finger on the reader'; \
             while :; do sleep 0.02; done",
        ]);
        let started = Instant::now();
        let mut polls = 0;

        let output = output_detached(command, None, Duration::from_secs(5), |_| {
            polls += 1;
            polls >= 5
        })
        .expect("command should be interrupted before the timeout");

        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(output.status.code(), Some(42));
        assert!(String::from_utf8_lossy(&output.stdout).contains("Place your finger"));
    }
}
