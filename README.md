# Linux Boot Analyzer TUI

[![CI](https://github.com/06ergin06/linux_boot_analyzer_tui/actions/workflows/ci.yml/badge.svg)](https://github.com/06ergin06/linux_boot_analyzer_tui/actions/workflows/ci.yml)

A terminal UI that analyses Linux boot time. Written in Rust with
[Ratatui](https://ratatui.rs).

It is a terminal rewrite of
[pardus-boot-analyzer](https://github.com/06ergin06/pardus-boot-analyzer). The
interface is in English and Turkish.

## Features

- **Analysis** – boot time, system info, the slowest services and what can be
  optimized.
- **Services** – list systemd units, search and filter them, and change their
  boot or current state: enable/disable at boot, start/stop now, combined
  enable+start or disable+stop, or mask/unmask.
- **Autostart** – manage the entries in `$XDG_CONFIG_HOME/autostart`
  (default `~/.config/autostart`).
- **Profiles** – apply a ready-made profile (Office, Developer, Minimum) or
  create your own.
- **Backups** – create a restore point and go back to it later.

## Screenshots

| Analysis | Services |
| --- | --- |
| ![Analysis tab](docs/screenshots/analysis.png) | ![Services tab](docs/screenshots/services.png) |

| Autostart | Profiles |
| --- | --- |
| ![Autostart tab](docs/screenshots/autostart.png) | ![Profiles tab](docs/screenshots/profiles.png) |

| Backups |
| --- |
| ![Backups tab](docs/screenshots/backups.png) |

## Requirements

- Linux with systemd.
- A terminal of at least 80x24. Below that the app draws a "Terminal too small"
  notice — with the size it needs — instead of the interface, and answers only
  the quit keys until the window grows.
- `sudo` for actions that need root. The password is asked inside the app.
- Rust 1.88 or newer to build it. The prebuilt binaries are statically linked,
  so any x86_64 or aarch64 Linux with systemd will run them.

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/06ergin06/linux_boot_analyzer_tui/master/install.sh | sh
```

The script verifies the download and puts the binary in `/usr/local/bin`, or in
`~/.local/bin` when it cannot.

### Arch Linux (AUR)

Install it on Arch Linux or Arch-based distributions (Manjaro, EndeavourOS, etc.) from the AUR:

```bash
yay -S linux-boot-analyzer-bin
```
or
```bash
paru -S linux-boot-analyzer-bin
```

### Prebuilt archive

Download the archive for your architecture from the
[releases page](https://github.com/06ergin06/linux_boot_analyzer_tui/releases),
unpack it and put the binary on your `PATH`.

### From source

Rust 1.88 or newer is needed:

```bash
git clone https://github.com/06ergin06/linux_boot_analyzer_tui
cd linux_boot_analyzer_tui
cargo build --release        # ./target/release/linux-boot-analyzer
```

## Run

```bash
linux-boot-analyzer
```

## Keys

`?` shows every key, and each tab lists its own keys at the bottom of the
screen. The common ones:

| Key | Action |
| --- | --- |
| `q` / `Esc` / `Ctrl-C` | quit |
| `Tab` | next tab (`1`–`5` jump to one) |
| `?` | help |
| `L` | change the language |

## Your files

The app uses `$XDG_CONFIG_HOME` (default `~/.config`). Its own files live in
`linux-boot-analyzer-tui/` there: the chosen language in `config.json`,
restore points in `backups/`, and the profiles you create in `profiles/`.
Autostart edits are written to `autostart/*.desktop` beside it. Reports
written with `w` go to `$XDG_STATE_HOME/linux-boot-analyzer-tui/reports/`
(default `~/.local/state/linux-boot-analyzer-tui/reports/`), or to the
directory given with `--report-dir`, and are also copied to the clipboard.

## License

GPL-3.0. The files in `assets/` are synced from
[systemd-service-db](https://github.com/06ergin06/systemd-service-db).
