//! Child processes with a deadline so a stuck command cannot freeze the UI.

use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn setsid() -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
}

const SIGINT: i32 = 2;
const SIGKILL: i32 = 9;
const READER_GRACE: Duration = Duration::from_millis(500);

// Set when the user quits: every in-flight command is killed instead of
// continuing as an orphan after the interface is gone.
static SHUTDOWN: AtomicBool = AtomicBool::new(false);
static ACTIVE_CHILDREN: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    TimedOut,
    Cancelled,
}

pub fn request_shutdown() {
    SHUTDOWN.store(true, Ordering::SeqCst);
}

pub fn wait_for_children(timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while ACTIVE_CHILDREN.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
}

struct ActiveChild;

impl ActiveChild {
    fn new() -> Self {
        ACTIVE_CHILDREN.fetch_add(1, Ordering::SeqCst);
        ActiveChild
    }
}

impl Drop for ActiveChild {
    fn drop(&mut self) {
        ACTIVE_CHILDREN.fetch_sub(1, Ordering::SeqCst);
    }
}

struct PipeBuffer {
    data: Mutex<Vec<u8>>,
    done: AtomicBool,
}

impl PipeBuffer {
    fn new() -> Arc<Self> {
        Arc::new(PipeBuffer {
            data: Mutex::new(Vec::new()),
            done: AtomicBool::new(false),
        })
    }

    fn snapshot(&self) -> Vec<u8> {
        self.data
            .lock()
            .map(|data| data.clone())
            .unwrap_or_default()
    }

    fn wait(&self, deadline: Instant) -> Vec<u8> {
        while !self.done.load(Ordering::Acquire) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        self.snapshot()
    }
}

pub fn output(
    mut command: Command,
    input: Option<&str>,
    timeout: Duration,
) -> Result<Output, Error> {
    // A new process group lets a timeout or shutdown kill everything the
    // command spawned, not just its direct child.
    command.process_group(0);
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
    let _active = ActiveChild::new();
    let stdin = child.stdin.take();
    let stdout = spawn_reader(child.stdout.take());
    let stderr = spawn_reader(child.stderr.take());

    let stdin_result = input.and_then(|text| {
        stdin.map(|mut stdin| {
            let bytes = text.as_bytes().to_vec();
            let (sender, receiver) = mpsc::channel();
            thread::spawn(move || {
                let result = match stdin.write_all(&bytes) {
                    Ok(()) => Ok(()),
                    Err(err) if err.kind() == ErrorKind::BrokenPipe => Ok(()),
                    Err(err) => Err(err),
                };
                let _ = sender.send(result);
            });
            receiver
        })
    });

    let deadline = Instant::now() + timeout;
    let mut cancelled = false;
    let status = loop {
        if SHUTDOWN.load(Ordering::SeqCst) {
            terminate(&mut child);
            return Err(Error::Cancelled);
        }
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
                terminate(&mut child);
                return Err(Error::TimedOut);
            }
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(err) => {
                terminate(&mut child);
                return Err(Error::Io(err));
            }
        }
    };

    if let Some(receiver) = stdin_result
        && let Ok(Err(err)) = receiver.recv_timeout(READER_GRACE)
    {
        return Err(Error::Io(err));
    }

    // A grandchild that inherited the pipes can keep them open forever after
    // the direct child exits; never block the caller past this grace period,
    // and keep whatever was already read.
    let reader_deadline = Instant::now() + READER_GRACE;
    let stdout = stdout.wait(reader_deadline);
    let stderr = stderr.wait(reader_deadline);

    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

fn spawn_reader<R: Read + Send + 'static>(pipe: Option<R>) -> Arc<PipeBuffer> {
    let buffer = PipeBuffer::new();
    let thread_buffer = Arc::clone(&buffer);
    thread::spawn(move || {
        if let Some(mut pipe) = pipe {
            let mut chunk = [0u8; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(count) => {
                        if let Ok(mut data) = thread_buffer.data.lock() {
                            data.extend_from_slice(&chunk[..count]);
                        }
                    }
                    Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        }
        thread_buffer.done.store(true, Ordering::Release);
    });
    buffer
}

fn terminate(child: &mut Child) {
    let pid = child.id() as i32;
    // output() puts the child in its own process group and output_detached()
    // gives it a new session, so the group id equals the child pid.
    unsafe {
        kill(-pid, SIGKILL);
    }
    let _ = child.kill();
    let _ = child.wait();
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
    fn a_grandchild_holding_the_pipe_does_not_block_the_result() {
        let mut command = Command::new("sh");
        command.args(["-c", "sleep 5 & echo done"]);
        let started = Instant::now();

        let output = output(command, None, Duration::from_secs(10)).expect("command should finish");

        assert!(String::from_utf8_lossy(&output.stdout).contains("done"));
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
