//! Reads and edits `~/.config/autostart/*.desktop` entries.

use std::fs;
use std::path::{Path, PathBuf};

use crate::config;
use crate::file;
use crate::i18n;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutostartEntry {
    pub path: PathBuf,
    pub name: String,
    pub exec: String,
    pub comment: String,
    pub icon: String,
    pub delay: u32,
    pub enabled: bool,
}

fn dir() -> Option<PathBuf> {
    config::autostart_dir()
}

pub fn entries() -> Result<Vec<AutostartEntry>, String> {
    let Some(dir) = dir() else {
        return Ok(Vec::new());
    };
    let listing = match fs::read_dir(&dir) {
        Ok(listing) => listing,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(i18n::fill(
                i18n::t("err_read_path"),
                &[&dir.display().to_string(), &err.to_string()],
            ));
        }
    };

    let mut entries = Vec::new();
    for item in listing.flatten() {
        let path = item.path();
        let is_desktop = path
            .extension()
            .is_some_and(|extension| extension == "desktop");
        if is_desktop && let Ok(contents) = fs::read_to_string(&path) {
            entries.push(parse(&path, &contents));
        }
    }

    entries.sort_by_key(|entry| entry.name.to_lowercase());
    Ok(entries)
}

pub fn parse(path: &Path, contents: &str) -> AutostartEntry {
    let mut entry = AutostartEntry {
        path: path.to_path_buf(),
        name: String::new(),
        exec: String::new(),
        comment: String::new(),
        icon: "system-run".to_string(),
        delay: 0,
        enabled: true,
    };

    // The two "do not start me" keys are independent: the entry is enabled
    // only when neither of them says otherwise.
    let mut gnome_enabled = true;
    let mut hidden = false;
    let mut exec_delay = 0u32;
    let mut gnome_delay: Option<u32> = None;

    for line in entry_lines(contents) {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        match key.trim() {
            "Name" => entry.name = value.to_string(),
            "Exec" => {
                let (delay, command) = split_delay(value.trim());
                entry.exec = command;
                exec_delay = delay;
            }
            "Comment" => entry.comment = value.to_string(),
            "Icon" => entry.icon = value.to_string(),
            "X-GNOME-Autostart-enabled" => {
                gnome_enabled = value.trim().eq_ignore_ascii_case("true");
            }
            "Hidden" => hidden = value.trim().eq_ignore_ascii_case("true"),
            "X-GNOME-Autostart-Delay" => {
                if let Ok(delay) = value.trim().parse() {
                    gnome_delay = Some(delay);
                }
            }
            _ => {}
        }
    }

    // X-GNOME-Autostart-Delay wins over the Exec wrapper regardless of the
    // line order in the file.
    entry.delay = gnome_delay.unwrap_or(exec_delay);
    entry.enabled = gnome_enabled && !hidden;
    entry
}

fn entry_lines(contents: &str) -> impl Iterator<Item = &str> {
    // A file without any group header is treated as one Desktop Entry (some
    // tools write such files); once groups exist, only [Desktop Entry] counts.
    let has_groups = contents.lines().any(|line| line.trim().starts_with('['));
    let mut in_entry = !has_groups;
    contents.lines().filter(move |line| {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line.starts_with("[Desktop Entry]");
            return false;
        }
        in_entry
    })
}

fn split_delay(exec: &str) -> (u32, String) {
    let original = exec.to_string();
    let Some((body, single_quoted)) = sh_c_body(exec) else {
        return (0, original);
    };
    let Some(rest) = body.strip_prefix("sleep ") else {
        return (0, original);
    };

    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let Ok(delay) = digits.parse::<u32>() else {
        return (0, original);
    };

    let after = rest[digits.len()..].trim_start();
    let Some(command) = after.strip_prefix("&&") else {
        return (0, original);
    };

    let command = command.trim();
    if command.is_empty() {
        return (0, original);
    }

    (delay, unescape(command, single_quoted))
}

fn sh_c_body(exec: &str) -> Option<(&str, bool)> {
    let rest = exec.trim().strip_prefix("sh -c ")?;
    let rest = rest.trim();
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }

    let body = rest.strip_prefix(quote)?.strip_suffix(quote)?;
    Some((body, quote == '\''))
}

fn unescape(command: &str, single_quoted: bool) -> String {
    if single_quoted {
        // Inside single quotes every character is literal; the quote itself is
        // written as `'\''`.
        return command.replace("'\\''", "'");
    }

    let mut out = String::with_capacity(command.len());
    let mut chars = command.chars();
    while let Some(current) = chars.next() {
        if current != '\\' {
            out.push(current);
            continue;
        }
        match chars.next() {
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

// The `Exec=` value: a `sh -c 'sleep N && cmd'` wrapper when there is a delay.
// The command is kept verbatim: desktop field codes like `%U` and literal `%%`
// must survive a toggle or delay edit unchanged.
fn exec_line(command: &str, delay: u32) -> String {
    if delay == 0 || command.trim().is_empty() {
        return command.to_string();
    }

    let quoted = command.replace('\'', "'\\''");
    format!("sh -c 'sleep {delay} && {quoted}'")
}

fn bool_text(value: bool) -> String {
    if value { "true" } else { "false" }.to_string()
}

fn render(name: &str, exec: &str, comment: &str, icon: &str, enabled: bool, delay: u32) -> String {
    let mut lines = vec![
        "[Desktop Entry]".to_string(),
        "Type=Application".to_string(),
        format!("Name={name}"),
        format!("Exec={}", exec_line(exec, delay)),
        format!("Comment={comment}"),
        format!("Icon={icon}"),
        format!("X-GNOME-Autostart-enabled={}", bool_text(enabled)),
    ];
    if delay > 0 {
        lines.push(format!("X-GNOME-Autostart-Delay={delay}"));
    }

    lines.join("\n") + "\n"
}

pub fn add(name: &str, command: &str) -> Result<PathBuf, String> {
    let dir = dir().ok_or_else(|| i18n::t("err_no_config_dir").to_string())?;
    fs::create_dir_all(&dir).map_err(|err| {
        i18n::fill(
            i18n::t("err_create_dir"),
            &[&dir.display().to_string(), &err.to_string()],
        )
    })?;

    let path = unique_path(&dir, name);
    let contents = render(name, command, "", "system-run", true, 0);
    file::write_atomic(&path, contents.as_bytes()).map_err(|err| {
        i18n::fill(
            i18n::t("err_write_path"),
            &[&path.display().to_string(), &err.to_string()],
        )
    })?;

    Ok(path)
}

pub fn remove(path: &Path) -> Result<PathBuf, String> {
    let trash = config::trash_dir().ok_or_else(|| i18n::t("err_no_config_dir").to_string())?;
    remove_to(path, &trash)
}

fn remove_to(path: &Path, trash: &Path) -> Result<PathBuf, String> {
    file::move_to_trash(path, trash).map_err(|err| {
        i18n::fill(
            i18n::t("err_remove_path"),
            &[&path.display().to_string(), &err.to_string()],
        )
    })
}

pub fn set_delay(entry: &AutostartEntry, delay: u32) -> Result<(), String> {
    let (contents, current) = read_current(entry)?;
    let updated = update(&contents, &current, current.enabled, delay);
    write_entry(&entry.path, &updated)
}

// Two quick toggles may run before a reload delivers new entries; always
// invert the state on disk instead of the snapshot on screen.
pub fn toggle(entry: &AutostartEntry) -> Result<(), String> {
    let (contents, current) = read_current(entry)?;
    let updated = update(&contents, &current, !current.enabled, current.delay);
    write_entry(&entry.path, &updated)
}

fn read_current(entry: &AutostartEntry) -> Result<(String, AutostartEntry), String> {
    let contents = fs::read_to_string(&entry.path).map_err(|err| {
        i18n::fill(
            i18n::t("err_read_path"),
            &[&entry.path.display().to_string(), &err.to_string()],
        )
    })?;
    let current = parse(&entry.path, &contents);
    Ok((contents, current))
}

fn write_entry(path: &Path, contents: &str) -> Result<(), String> {
    file::write_atomic(path, contents.as_bytes()).map_err(|err| {
        i18n::fill(
            i18n::t("err_write_path"),
            &[&path.display().to_string(), &err.to_string()],
        )
    })
}

fn update(contents: &str, entry: &AutostartEntry, enabled: bool, delay: u32) -> String {
    let fields: [(&str, String); 4] = [
        ("Exec", exec_line(&entry.exec, delay)),
        ("X-GNOME-Autostart-enabled", bool_text(enabled)),
        ("X-GNOME-Autostart-Delay", delay.to_string()),
        // Keeps the two "do not start me" keys saying the same thing, but only
        // when the file already uses this one; it is never added.
        ("Hidden", bool_text(!enabled)),
    ];

    let has_groups = contents.lines().any(|line| line.trim().starts_with('['));
    let mut in_entry = !has_groups;
    let mut seen = [false; 4];
    let mut lines: Vec<String> = Vec::new();

    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_entry = trimmed.starts_with("[Desktop Entry]");
            lines.push(line.to_string());
            continue;
        }

        let index = in_entry
            .then(|| trimmed.split_once('=').map(|(key, _)| key.trim()))
            .flatten()
            .and_then(|key| fields.iter().position(|(name, _)| *name == key));

        match index {
            Some(index) => {
                seen[index] = true;
                lines.push(format!("{}={}", fields[index].0, fields[index].1));
            }
            None => lines.push(line.to_string()),
        }
    }

    // A key the file did not have is only added when it carries information:
    // the command itself, the enabled flag, and a delay worth waiting for.
    let missing: Vec<String> = fields
        .iter()
        .enumerate()
        .filter(|(index, (name, _))| {
            !seen[*index]
                && *name != "Hidden"
                && !(*name == "X-GNOME-Autostart-Delay" && delay == 0)
        })
        .map(|(_, (name, value))| format!("{name}={value}"))
        .collect();

    if !missing.is_empty() {
        match lines
            .iter()
            .position(|line| line.trim() == "[Desktop Entry]")
        {
            Some(index) => {
                lines.splice(index + 1..index + 1, missing);
            }
            None => {
                let mut block = vec!["[Desktop Entry]".to_string()];
                block.extend(missing);
                lines.splice(0..0, block);
            }
        }
    }

    let mut text = lines.join("\n");
    text.push('\n');
    text
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let slug: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-'))
        .collect();
    let slug = slug.trim().replace(' ', "_").to_lowercase();
    let slug = if slug.is_empty() {
        "autostart".to_string()
    } else {
        slug
    };

    let mut path = dir.join(format!("{slug}.desktop"));
    let mut counter = 1;
    while path.exists() {
        path = dir.join(format!("{slug}_{counter}.desktop"));
        counter += 1;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_entry(case: &str, contents: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("opencode-autostart-{case}.desktop"));
        fs::write(&path, contents).expect("temporary file must be writable");
        path
    }

    #[test]
    fn parses_a_desktop_entry() {
        let entry = parse(
            Path::new("/tmp/example.desktop"),
            "[Desktop Entry]\nType=Application\nName=My App\nExec=myapp --flag\n\
             Comment=Test\nIcon=my-icon\nX-GNOME-Autostart-enabled=false\n",
        );

        assert_eq!(entry.name, "My App");
        assert_eq!(entry.exec, "myapp --flag");
        assert_eq!(entry.comment, "Test");
        assert_eq!(entry.icon, "my-icon");
        assert!(!entry.enabled);
        assert_eq!(entry.delay, 0);
    }

    #[test]
    fn extracts_a_sleep_delay() {
        let entry = parse(
            Path::new("/tmp/example.desktop"),
            "Name=Delayed\nExec=sh -c \"sleep 15 && myapp\"\n",
        );
        assert_eq!(entry.delay, 15);
        assert_eq!(entry.exec, "myapp");
    }

    #[test]
    fn a_hidden_entry_counts_as_disabled() {
        let entry = parse(
            Path::new("/tmp/example.desktop"),
            "Name=Hidden\nExec=myapp\nHidden=true\n",
        );
        assert!(!entry.enabled);
    }

    #[test]
    fn ignores_commands_without_a_delay() {
        assert_eq!(split_delay("myapp"), (0, "myapp".to_string()));
        assert_eq!(split_delay("sleepy-app"), (0, "sleepy-app".to_string()));
        assert_eq!(
            split_delay("sh -c \"sleep 5 myapp\""),
            (0, "sh -c \"sleep 5 myapp\"".to_string())
        );
    }

    #[test]
    fn keeps_a_command_that_holds_a_quote() {
        let wrapped = exec_line("notify-send 'hi there'", 5);
        assert_eq!(wrapped, "sh -c 'sleep 5 && notify-send '\\''hi there'\\'''");
        assert_eq!(
            split_delay(&wrapped),
            (5, "notify-send 'hi there'".to_string())
        );
    }

    #[test]
    fn render_round_trips_through_parse() {
        let contents = render("My App", "myapp --flag", "A comment", "my-icon", false, 7);
        let entry = parse(Path::new("/tmp/roundtrip.desktop"), &contents);

        assert_eq!(entry.name, "My App");
        assert_eq!(entry.exec, "myapp --flag");
        assert_eq!(entry.comment, "A comment");
        assert_eq!(entry.icon, "my-icon");
        assert!(!entry.enabled);
        assert_eq!(entry.delay, 7);
    }

    #[test]
    fn without_delay_no_wrapper_or_delay_key_is_written() {
        let contents = render("Plain", "plainapp", "", "system-run", true, 0);
        assert!(contents.contains("Exec=plainapp\n"));
        assert!(!contents.contains("X-GNOME-Autostart-Delay"));
    }

    #[test]
    fn saving_keeps_the_keys_it_does_not_own() {
        let path = temp_entry(
            "keep-keys",
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=App\n\
             Name[tr]=Uygulama\n\
             Exec=app\n\
             Icon=app\n\
             OnlyShowIn=GNOME;\n\
             X-GNOME-Autostart-enabled=true\n\
             \n\
             [Desktop Action extra]\n\
             Name=Extra\n\
             Exec=other-action\n",
        );
        let entry = parse(&path, &fs::read_to_string(&path).expect("read"));
        set_delay(&entry, 4).expect("save must succeed");

        let saved = fs::read_to_string(&path).expect("read");
        let _ = fs::remove_file(&path);

        assert!(saved.contains("Name[tr]=Uygulama\n"), "{saved}");
        assert!(saved.contains("OnlyShowIn=GNOME;\n"), "{saved}");
        assert!(saved.contains("Exec=sh -c 'sleep 4 && app'\n"), "{saved}");
        assert!(saved.contains("X-GNOME-Autostart-Delay=4\n"), "{saved}");
        assert!(saved.contains("Exec=other-action\n"), "{saved}");
        assert!(saved.contains("[Desktop Action extra]\n"), "{saved}");
    }

    #[test]
    fn enabling_clears_a_hidden_flag() {
        let path = temp_entry(
            "hidden",
            "[Desktop Entry]\nName=App\nExec=app\nHidden=true\n",
        );
        let entry = parse(&path, &fs::read_to_string(&path).expect("read"));
        assert!(!entry.enabled);

        toggle(&entry).expect("save must succeed");
        let saved = fs::read_to_string(&path).expect("read");
        let _ = fs::remove_file(&path);

        assert!(saved.contains("Hidden=false\n"), "{saved}");
        assert!(
            saved.contains("X-GNOME-Autostart-enabled=true\n"),
            "{saved}"
        );
        assert!(parse(&path, &saved).enabled);
    }

    #[test]
    fn disabling_writes_the_enabled_key() {
        let path = temp_entry("disable", "[Desktop Entry]\nName=App\nExec=app\n");
        let entry = parse(&path, &fs::read_to_string(&path).expect("read"));

        toggle(&entry).expect("save must succeed");
        let saved = fs::read_to_string(&path).expect("read");
        let _ = fs::remove_file(&path);

        assert!(
            saved.contains("X-GNOME-Autostart-enabled=false\n"),
            "{saved}"
        );
        assert!(!saved.contains("Hidden="), "{saved}");
        assert!(!parse(&path, &saved).enabled);
    }

    #[test]
    fn a_missing_key_is_added_inside_the_entry_group() {
        let path = temp_entry(
            "add-key",
            "[Desktop Entry]\nName=App\nExec=app\n\n[Desktop Action extra]\nExec=other\n",
        );
        let entry = parse(&path, &fs::read_to_string(&path).expect("read"));

        set_delay(&entry, 3).expect("save must succeed");
        let saved = fs::read_to_string(&path).expect("read");
        let _ = fs::remove_file(&path);

        let added = saved.find("X-GNOME-Autostart-Delay=3").expect("delay key");
        let action = saved.find("[Desktop Action extra]").expect("action group");
        assert!(added < action, "{saved}");
        assert!(saved.contains("Exec=sh -c 'sleep 3 && app'\n"), "{saved}");
        assert!(saved.ends_with("Exec=other\n"), "{saved}");
    }

    #[test]
    fn removing_a_delay_unwraps_the_command() {
        let path = temp_entry(
            "unwrap",
            "[Desktop Entry]\nName=App\nExec=app\nX-GNOME-Autostart-Delay=9\n",
        );
        let entry = parse(&path, &fs::read_to_string(&path).expect("read"));
        assert_eq!(entry.delay, 9);

        set_delay(&entry, 0).expect("save must succeed");
        let saved = fs::read_to_string(&path).expect("read");
        let _ = fs::remove_file(&path);

        assert!(saved.contains("Exec=app\n"), "{saved}");
        assert!(saved.contains("X-GNOME-Autostart-Delay=0\n"), "{saved}");
    }

    #[test]
    fn toggle_uses_the_file_state_not_the_stale_entry() {
        let path = temp_entry(
            "stale-toggle",
            "[Desktop Entry]\nName=App\nExec=app\nX-GNOME-Autostart-enabled=false\n",
        );
        let stale = parse(
            &path,
            "[Desktop Entry]\nName=App\nExec=app\nX-GNOME-Autostart-enabled=true\n",
        );

        toggle(&stale).expect("toggle must succeed");
        let saved = fs::read_to_string(&path).expect("read");
        let _ = fs::remove_file(&path);

        assert!(
            saved.contains("X-GNOME-Autostart-enabled=true\n"),
            "{saved}"
        );
        assert!(parse(&path, &saved).enabled);
    }

    #[test]
    fn stray_lines_before_the_first_group_are_ignored() {
        let entry = parse(
            Path::new("/tmp/p.desktop"),
            "Name=Stray\nExec=stray\n[Other]\nName=Other\n\
             [Desktop Entry]\nName=Right\nExec=app\n",
        );

        assert_eq!(entry.name, "Right");
        assert_eq!(entry.exec, "app");
    }

    #[test]
    fn update_ignores_the_preamble_and_accepts_spaced_keys() {
        let path = temp_entry(
            "preamble-update",
            "Exec=stray\n[Desktop Entry]\nName=App\nExec = myapp\n",
        );
        let entry = parse(&path, "[Desktop Entry]\nName=App\nExec = myapp\n");
        assert_eq!(entry.exec, "myapp");

        toggle(&entry).expect("toggle must succeed");
        let saved = fs::read_to_string(&path).expect("read");
        let _ = fs::remove_file(&path);

        assert!(saved.starts_with("Exec=stray\n"), "{saved}");
        assert!(saved.contains("Exec=myapp\n"), "{saved}");
        assert!(!saved.contains("Exec = myapp"), "{saved}");
        assert!(
            saved.contains("X-GNOME-Autostart-enabled=false\n"),
            "{saved}"
        );
    }

    #[test]
    fn saving_creates_a_missing_desktop_entry_group() {
        let path = temp_entry("no-group", "Exec=app\n");
        let entry = parse(&path, &fs::read_to_string(&path).expect("read"));

        set_delay(&entry, 3).expect("save must succeed");
        let saved = fs::read_to_string(&path).expect("read");
        let _ = fs::remove_file(&path);

        assert!(saved.starts_with("[Desktop Entry]\n"), "{saved}");
        assert!(saved.contains("Exec=sh -c 'sleep 3 && app'\n"), "{saved}");
        assert!(
            saved.contains("X-GNOME-Autostart-enabled=true\n"),
            "{saved}"
        );
    }

    #[test]
    fn exec_field_codes_and_literal_percent_are_preserved() {
        for value in ["myapp %U", "myapp %f %u", "myapp 100%%"] {
            let contents = format!("[Desktop Entry]\nName=App\nExec={value}\n");
            let entry = parse(Path::new("/tmp/p.desktop"), &contents);

            assert_eq!(entry.exec, value);
            assert_eq!(exec_line(&entry.exec, 0), value);
        }

        let entry = parse(
            Path::new("/tmp/p.desktop"),
            "[Desktop Entry]\nName=App\nExec=myapp %U\n",
        );
        assert_eq!(exec_line(&entry.exec, 5), "sh -c 'sleep 5 && myapp %U'");
        assert_eq!(
            split_delay(&exec_line(&entry.exec, 5)),
            (5, "myapp %U".to_string())
        );
    }

    #[test]
    fn gnome_delay_wins_over_the_exec_wrapper_regardless_of_order() {
        let first = parse(
            Path::new("/tmp/p.desktop"),
            "X-GNOME-Autostart-Delay=0\nExec=sh -c 'sleep 5 && app'\n",
        );
        assert_eq!(first.delay, 0);

        let second = parse(
            Path::new("/tmp/p.desktop"),
            "Exec=sh -c 'sleep 5 && app'\nX-GNOME-Autostart-Delay=2\n",
        );
        assert_eq!(second.delay, 2);
        assert_eq!(second.exec, "app");
    }

    #[test]
    fn removing_an_entry_moves_it_to_trash() {
        let path = temp_entry("remove-trash", "[Desktop Entry]\nName=App\nExec=app\n");
        let trash = std::env::temp_dir().join("opencode-autostart-remove-trash");
        let _ = fs::remove_dir_all(&trash);

        let moved = remove_to(&path, &trash).expect("remove entry");

        assert!(!path.exists());
        assert_eq!(moved, trash.join("opencode-autostart-remove-trash.desktop"));
        assert!(moved.exists());
        let _ = fs::remove_dir_all(&trash);
    }

    #[test]
    fn unique_path_uses_a_slugified_name() {
        let dir = Path::new("/nonexistent-autostart-dir");
        assert_eq!(
            unique_path(dir, "My Great App"),
            dir.join("my_great_app.desktop")
        );
        assert_eq!(unique_path(dir, "  "), dir.join("autostart.desktop"));
    }
}
