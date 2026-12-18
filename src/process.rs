//! Child processes with a deadline so a stuck command cannot freeze the UI.

use std::io::{self, ErrorKind, Read, Write};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    TimedOut,
}

pub fn output(
    mut command: Command,
    input: Option<&str>,
    timeout: Duration,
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
    let status = loop {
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
}
