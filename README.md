# BootFN TUI

**Boot Faster Now**

[![CI](https://github.com/06ergin06/bootfn-tui/actions/workflows/ci.yml/badge.svg)](https://github.com/06ergin06/bootfn-tui/actions/workflows/ci.yml)

BootFN TUI (`bootfn-tui`) is a terminal UI that analyses Linux boot time and
manages systemd services, written in Rust with [Ratatui](https://ratatui.rs).

BootFN TUI was formerly published as Linux Boot Analyzer TUI. It is a
terminal rewrite of
[pardus-boot-analyzer](https://github.com/06ergin06/pardus-boot-analyzer).
The interface is in English and Turkish.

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
| ![Analysis tab](https://raw.githubusercontent.com/06ergin06/bootfn-tui/master/docs/screenshots/analysis.png) | ![Services tab](https://raw.githubusercontent.com/06ergin06/bootfn-tui/master/docs/screenshots/services.png) |

| Autostart | Profiles |
| --- | --- |
| ![Autostart tab](https://raw.githubusercontent.com/06ergin06/bootfn-tui/master/docs/screenshots/autostart.png) | ![Profiles tab](https://raw.githubusercontent.com/06ergin06/bootfn-tui/master/docs/screenshots/profiles.png) |

| Backups |
| --- |
| ![Backups tab](https://raw.githubusercontent.com/06ergin06/bootfn-tui/master/docs/screenshots/backups.png) |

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
curl -fsSL https://raw.githubusercontent.com/06ergin06/bootfn-tui/master/install.sh | sh
```

The script verifies the download and puts the `bootfn-tui` binary in
`/usr/local/bin`, or in `~/.local/bin` when it cannot.

### Arch Linux (AUR)

Install it on Arch Linux or Arch-based distributions (Manjaro, EndeavourOS, etc.) from the AUR:

```bash
yay -S bootfn-tui-bin
```
or
```bash
paru -S bootfn-tui-bin
```

### Prebuilt archive

Download the archive for your architecture from the
[releases page](https://github.com/06ergin06/bootfn-tui/releases),
unpack it and put the `bootfn-tui` binary on your `PATH`.

### From source

Rust 1.88 or newer is needed:

```bash
git clone https://github.com/06ergin06/bootfn-tui
cd bootfn-tui
cargo build --release        # ./target/release/bootfn-tui
```

## Run

```bash
bootfn-tui
```

## Keys

`?` shows the key list, and each tab lists its own keys at the bottom of the
screen. The common ones:

| Key | Action |
| --- | --- |
| `q` / `Ctrl-C` | quit (when a dialog or search is open, `Esc` closes it first) |
| `Tab` | next tab (`1`–`5` jump to one) |
| `J` / `K` | scroll the detail pane (Services, Profiles, Autostart, Backups) |
| `PageUp` / `PageDown` | scroll the detail pane or the analysis page |
| `?` | help |
| `L` | change the language |

Mouse: clicking a tab or a list row selects it; the wheel scrolls the active list,
the detail pane (Services, Profiles, Autostart, Backups) or the Analysis page.

## Your files

The app uses `$XDG_CONFIG_HOME` (default `~/.config`). Its own files live in
`bootfn-tui/` there: the chosen language in `config.json`, restore points in
`backups/`, and the profiles you create in `profiles/`. Autostart edits are
written to `autostart/*.desktop` beside it. Reports written with `w` go to
`$XDG_STATE_HOME/bootfn-tui/reports/` (default
`~/.local/state/bootfn-tui/reports/`), or to the directory given with
`--report-dir`, and are also copied to the clipboard.

Upgrading from Linux Boot Analyzer TUI: `config.json` is read from
`linux-boot-analyzer-tui/` when the new `bootfn-tui/config.json` is missing or
invalid, and restore points and custom profiles from both directories are
listed together. New files are always written under `bootfn-tui/`; old files
are not changed or deleted automatically, and old reports are not read.

## License

GPL-3.0. The JSON files in `assets/` are synced from
[systemd-service-db](https://github.com/06ergin06/systemd-service-db).
