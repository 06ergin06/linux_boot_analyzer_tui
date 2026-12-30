//! Privileged `systemctl` through `sudo -S`: the password goes to stdin and
//! unit names are passed as arguments, never through a shell.

use std::fs;
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::i18n;
use crate::process;

const SUDO_TIMEOUT: Duration = Duration::from_secs(30);
const FINGERPRINT_CANCEL_DELAY: Duration = Duration::from_millis(300);
const FINGERPRINT_WATCH_WINDOW: Duration = Duration::from_secs(2);

const PAM_FILES: [&str; 3] = [
    "/etc/pam.d/sudo",
    "/etc/pam.d/system-auth",
    "/etc/pam.d/common-auth",
];

// `pam_fprintd` is `sufficient` on most distributions and runs before
// `pam_unix`, so sudo waits for a fingerprint even though the TUI already has
// the password on stdin. Setting DBUS_SYSTEM_BUS_ADDRESS does not stop it:
// sudo is setuid and sd-bus calls secure_getenv(). Instead, sudo is started
// without a controlling terminal and its /proc status is watched; while PAM
// verification runs, sudo blocks SIGINT (SigBlk has bit 1 set). After a short
// grace period a SIGINT cancels the scan: pam_fprintd returns
// PAM_AUTHINFO_UNAVAIL and PAM falls through to pam_unix.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Enable,
    EnableAndStart,
    Disable,
    Start,
    Stop,
    DisableAndStop,
    Mask,
    Unmask,
}

impl Action {
    pub const ALL: [Action; 8] = [
        Action::Enable,
        Action::EnableAndStart,
        Action::Disable,
        Action::Start,
        Action::Stop,
        Action::DisableAndStop,
        Action::Mask,
        Action::Unmask,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Action::Enable => i18n::t("tui_action_enable"),
            Action::EnableAndStart => i18n::t("tui_action_enable_start"),
            Action::Disable => i18n::t("tui_action_disable"),
            Action::Start => i18n::t("tui_action_start"),
            Action::Stop => i18n::t("tui_action_stop"),
            Action::DisableAndStop => i18n::t("tui_action_disable_stop"),
            Action::Mask => i18n::t("tui_action_mask"),
            Action::Unmask => i18n::t("tui_action_unmask"),
        }
    }

    pub fn prompt_key(self) -> &'static str {
        match self {
            Action::Enable => "tui_prompt_enable",
            Action::EnableAndStart => "tui_prompt_enable_start",
            Action::Disable => "tui_prompt_disable",
            Action::Start => "tui_prompt_start",
            Action::Stop => "tui_prompt_stop",
            Action::DisableAndStop => "tui_prompt_disable_stop",
            Action::Mask => "tui_prompt_mask",
            Action::Unmask => "tui_prompt_unmask",
        }
    }

    fn verb(self) -> &'static str {
        match self {
            Action::Enable => "enable",
            Action::EnableAndStart => "enable",
            Action::Disable => "disable",
            Action::Start => "start",
            Action::Stop => "stop",
            Action::DisableAndStop => "disable",
            Action::Mask => "mask",
            Action::Unmask => "unmask",
        }
    }
}

pub fn systemctl(action: Action, unit: &str, password: &str) -> Result<String, String> {
    if matches!(action, Action::EnableAndStart | Action::DisableAndStop) {
        return run(
            &[
                "systemctl",
                "--no-pager",
                "--no-ask-password",
                action.verb(),
                "--now",
                unit,
            ],
            password,
        );
    }
    systemctl_many(action.verb(), &[unit], password)
}

pub fn systemctl_many(verb: &str, units: &[&str], password: &str) -> Result<String, String> {
    if units.is_empty() {
        return Ok(String::new());
    }

    let mut args: Vec<&str> = vec!["systemctl", "--no-pager", "--no-ask-password", verb];
    args.extend_from_slice(units);
    run(&args, password)
}

fn pam_fprintd_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();

    *CACHED.get_or_init(|| {
        PAM_FILES
            .iter()
            .any(|path| fs::read_to_string(path).is_ok_and(|config| loads_fprintd(&config)))
    })
}

fn loads_fprintd(config: &str) -> bool {
    config
        .lines()
        .map(str::trim_start)
        .any(|line| !line.starts_with('#') && line.contains("pam_fprintd"))
}

fn is_fingerprint_prompt(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "place your ",
        "swipe your ",
        "remove your finger",
        "your finger was",
        "finger scan was",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn strip_fingerprint_prompts(text: &str) -> String {
    text.lines()
        .filter(|line| !is_fingerprint_prompt(line))
        .collect::<Vec<_>>()
        .join("\n")
}

fn sigint_blocked(status: &str) -> bool {
    status
        .lines()
        .find_map(|line| line.strip_prefix("SigBlk:"))
        .and_then(|value| u64::from_str_radix(value.trim(), 16).ok())
        .is_some_and(|mask| mask & 0x2 != 0)
}

fn child_blocks_sigint(pid: u32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/status")).is_ok_and(|status| sigint_blocked(&status))
}

pub fn has_cached_credentials() -> bool {
    let mut command = Command::new("sudo");
    command.args(["-n", "true"]).env("LC_ALL", "C");
    process::output(command, None, Duration::from_secs(1))
        .is_ok_and(|output| output.status.success())
}

pub fn run(args: &[&str], password: &str) -> Result<String, String> {
    let mut command = Command::new("sudo");
    let use_cached_credentials = password.is_empty();
    if use_cached_credentials {
        command.arg("-n");
    } else {
        command.arg("-S");
    }
    command.args(args).env("LC_ALL", "C");

    let input = (!use_cached_credentials).then(|| format!("{password}\n"));
    let output = if pam_fprintd_enabled() && !use_cached_credentials {
        let input = input.as_deref().unwrap_or_default();
        let started = Instant::now();
        let mut blocked_since = None;
        process::output_detached(command, Some(input), SUDO_TIMEOUT, |pid| {
            if started.elapsed() > FINGERPRINT_WATCH_WINDOW {
                return false;
            }
            if !child_blocks_sigint(pid) {
                blocked_since = None;
                return false;
            }
            let since = *blocked_since.get_or_insert_with(Instant::now);
            since.elapsed() >= FINGERPRINT_CANCEL_DELAY
        })
    } else {
        process::output(command, input.as_deref(), SUDO_TIMEOUT)
    }
    .map_err(|err| match err {
        process::Error::TimedOut => i18n::fill(i18n::t("err_timeout"), &["sudo"]),
        process::Error::Cancelled => i18n::fill(i18n::t("err_cancelled"), &["sudo"]),
        process::Error::Io(err) => i18n::fill(i18n::t("err_sudo"), &[&err.to_string()]),
    })?;

    let stdout = strip_fingerprint_prompts(&String::from_utf8_lossy(&output.stdout));
    let stderr = strip_fingerprint_prompts(&String::from_utf8_lossy(&output.stderr));

    if output.status.success() {
        Ok(stdout.trim().to_string())
    } else {
        let message = stderr.trim();
        if message.is_empty() {
            Err(stdout.trim().to_string())
        } else {
            Err(message.to_string())
        }
    }
}

pub fn is_auth_failure(message: &str) -> bool {
    let lower = message.to_lowercase();
    lower.contains("incorrect password")
        || lower.contains("sorry, try again")
        || lower.contains("no password was provided")
        || lower.contains("a password is required")
}

#[cfg(test)]
mod tests {
    use super::{
        is_auth_failure, is_fingerprint_prompt, loads_fprintd, sigint_blocked,
        strip_fingerprint_prompts,
    };

    #[test]
    fn recognizes_sudo_auth_failures() {
        assert!(is_auth_failure("Sorry, try again."));
        assert!(is_auth_failure("1 incorrect password attempt"));
        assert!(is_auth_failure("sudo: a password is required"));
        assert!(!is_auth_failure(
            "Failed to start docker.service: Unit not found"
        ));
    }

    #[test]
    fn fprintd_enabled_pam_stacks_are_detected() {
        assert!(loads_fprintd("auth sufficient pam_fprintd.so\n"));
        assert!(loads_fprintd(
            "#%PAM-1.0\nauth\tsufficient\tpam_fprintd.so\n"
        ));
        assert!(!loads_fprintd("auth include system-auth\n"));
        assert!(!loads_fprintd("#auth sufficient pam_fprintd.so\n"));
        assert!(!loads_fprintd(""));
    }

    #[test]
    fn detects_the_fingerprint_prompts_of_pam_fprintd() {
        assert!(is_fingerprint_prompt(
            "Place your right index finger on the fingerprint reader"
        ));
        assert!(is_fingerprint_prompt(
            "Swipe your left thumb across /dev/hidraw0"
        ));
        assert!(is_fingerprint_prompt(
            "Remove your finger, and try swiping your finger again"
        ));
        assert!(is_fingerprint_prompt(
            "Your finger was not centered, try swiping your finger again"
        ));
        assert!(!is_fingerprint_prompt("Started docker.service."));
        assert!(!is_fingerprint_prompt(
            "Failed to start fingerprint.service"
        ));
    }

    #[test]
    fn strips_prompt_lines_from_captured_output() {
        let output = "Place your finger on the fingerprint reader\nStarted docker.service.\n";
        assert_eq!(strip_fingerprint_prompts(output), "Started docker.service.");
    }

    #[test]
    fn detects_a_blocked_sigint_in_proc_status() {
        assert!(sigint_blocked(
            "Name:\tsudo\nState:\tS (sleeping)\nSigBlk:\t0000000000000006\n"
        ));
        assert!(!sigint_blocked(
            "Name:\tsudo\nState:\tS (sleeping)\nSigBlk:\t0000000000000004\n"
        ));
        assert!(!sigint_blocked("Name:\tsudo\n"));
    }
}
