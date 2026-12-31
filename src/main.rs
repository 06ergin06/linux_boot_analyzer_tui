//! BootFN TUI: a terminal UI for analyzing boot time, originally a rewrite of
//! the Python `pardus-boot-analyzer` application.

mod app;
mod autostart;
mod backups;
mod clipboard;
mod config;
mod custom_profiles;
mod file;
mod filters;
mod i18n;
mod privilege;
mod process;
mod profiles;
mod service_db;
mod system;
mod ui;

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

use app::{App, LoaderMessage};
use crossterm::event::{self, Event};

const EVENT_POLL: Duration = Duration::from_millis(200);

const NAME: &str = env!("CARGO_PKG_NAME");
const VERSION: &str = env!("CARGO_PKG_VERSION");

const SIGHUP: i32 = 1;
const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;

static SIGNAL_QUIT: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    fn signal(signum: i32, handler: extern "C" fn(i32)) -> usize;
}

extern "C" fn request_quit(_: i32) {
    SIGNAL_QUIT.store(true, Ordering::Relaxed);
}

fn install_signal_handlers() {
    // SAFETY: the handler only stores into an atomic, which is signal-safe.
    unsafe {
        signal(SIGINT, request_quit);
        signal(SIGTERM, request_quit);
        signal(SIGHUP, request_quit);
    }
}

struct MouseCapture;

impl MouseCapture {
    fn enable() -> io::Result<Self> {
        crossterm::execute!(io::stdout(), crossterm::event::EnableMouseCapture)?;
        Ok(MouseCapture)
    }
}

impl Drop for MouseCapture {
    fn drop(&mut self) {
        let _ = crossterm::execute!(io::stdout(), crossterm::event::DisableMouseCapture);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cli {
    Run,
    Help,
    Version,
}

fn parse_cli(args: impl Iterator<Item = String>) -> Cli {
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Cli::Help,
            "-V" | "--version" => return Cli::Version,
            _ => {}
        }
    }
    Cli::Run
}

fn print_help() {
    println!("{NAME} {VERSION}");
    println!();
    println!("A terminal UI that analyses Linux boot time and manages systemd services.");
    println!();
    println!("Usage: {NAME} [OPTION]");
    println!();
    println!("Options:");
    println!("  -h, --help              print this help and exit");
    println!("  -V, --version           print the version and exit");
    println!("  --report-dir <DIR>     directory the 'w' report is written to");
    println!();
    println!("Without an option the interface starts. It is driven by the keyboard,");
    println!("so there is nothing else to pass in; press ? inside it for the key list.");
}

fn parse_report_dir(args: &[String]) -> Result<Option<std::path::PathBuf>, String> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--report-dir" {
            return match iter.next() {
                Some(value) if !value.is_empty() => Ok(Some(std::path::PathBuf::from(value))),
                _ => Err("--report-dir needs a directory".to_string()),
            };
        }
        if let Some(value) = arg.strip_prefix("--report-dir=") {
            if value.is_empty() {
                return Err("--report-dir needs a directory".to_string());
            }
            return Ok(Some(std::path::PathBuf::from(value)));
        }
    }
    Ok(None)
}

fn spawn_loader(sender: &Sender<LoaderMessage>, generation: u64) {
    let sender = sender.clone();
    thread::spawn(move || {
        let data = std::panic::catch_unwind(system::load)
            .map_err(|_| i18n::t("tui_worker_failed").to_string());
        let _ = sender.send(LoaderMessage { generation, data });
    });
}

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    match parse_cli(args.iter().cloned()) {
        Cli::Help => {
            print_help();
            return Ok(());
        }
        Cli::Version => {
            println!("{NAME} {VERSION}");
            return Ok(());
        }
        Cli::Run => {}
    }
    let report_dir = match parse_report_dir(&args) {
        Ok(dir) => dir,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    };

    i18n::init();
    install_signal_handlers();
    let _mouse = MouseCapture::enable()?;

    // `ratatui::run` switches the terminal into raw mode and the alternate
    // screen, and restores it afterwards even if the closure panics.
    let result = ratatui::run(|terminal| {
        let (sender, receiver) = mpsc::channel();
        let mut app = App::new();
        app.report_dir = report_dir.clone();
        let generation = app.next_load_generation();
        spawn_loader(&sender, generation);

        while !app.should_quit {
            if SIGNAL_QUIT.load(Ordering::Relaxed) {
                app.should_quit = true;
                break;
            }

            app.expire_password();
            app.poll_data(&receiver);
            app.poll_command();
            terminal.draw(|frame| ui::render(frame, &app))?;

            // The keyboard has to know what the frame just showed: below the
            // minimum size only the notice is drawn, and then only the quit
            // keys are answered.
            let size = terminal.size()?;
            app.too_small = !ui::fits(size.width, size.height);

            // Anything the app queued for the clipboard goes out as an OSC 52
            // escape sequence, after the frame has been painted.
            if let Some(text) = app.take_clipboard() {
                clipboard::copy(&text);
            }

            match event::poll(EVENT_POLL) {
                Ok(true) => match event::read()? {
                    Event::Key(key) => app.handle_key(key),
                    Event::Mouse(mouse) => app.handle_mouse(mouse),
                    _ => {}
                },
                Ok(false) => {}
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                Err(err) => return Err(err),
            }

            if app.reload_requested {
                app.reload_requested = false;
                app.loading = true;
                let generation = app.next_load_generation();
                spawn_loader(&sender, generation);
            }
        }

        Ok(())
    });
    process::request_shutdown();
    process::wait_for_children(Duration::from_millis(500));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter().map(|arg| (*arg).to_string())
    }

    #[test]
    fn no_argument_starts_the_interface() {
        assert_eq!(parse_cli(args(&[])), Cli::Run);
        assert_eq!(parse_cli(args(&["--nonsense"])), Cli::Run);
    }

    #[test]
    fn help_and_version_are_recognised() {
        assert_eq!(parse_cli(args(&["-h"])), Cli::Help);
        assert_eq!(parse_cli(args(&["--help"])), Cli::Help);
        assert_eq!(parse_cli(args(&["-V"])), Cli::Version);
        assert_eq!(parse_cli(args(&["--version"])), Cli::Version);
    }

    #[test]
    fn the_signal_handler_requests_a_clean_quit() {
        SIGNAL_QUIT.store(false, Ordering::Relaxed);
        request_quit(SIGTERM);
        assert!(SIGNAL_QUIT.load(Ordering::Relaxed));
        SIGNAL_QUIT.store(false, Ordering::Relaxed);
    }

    #[test]
    fn report_dir_accepts_both_argument_forms() {
        let separated = vec!["--report-dir".to_string(), "/tmp/reports".to_string()];
        let joined = vec!["--report-dir=/tmp/reports".to_string()];

        assert_eq!(
            parse_report_dir(&separated),
            Ok(Some(std::path::PathBuf::from("/tmp/reports")))
        );
        assert_eq!(
            parse_report_dir(&joined),
            Ok(Some(std::path::PathBuf::from("/tmp/reports")))
        );
        assert_eq!(parse_report_dir(&[]), Ok(None));
    }

    #[test]
    fn report_dir_rejects_missing_or_empty_values() {
        assert!(parse_report_dir(&["--report-dir".to_string()]).is_err());
        assert!(parse_report_dir(&["--report-dir=".to_string()]).is_err());
        assert!(parse_report_dir(&["--report-dir".to_string(), String::new()]).is_err());
    }
}
