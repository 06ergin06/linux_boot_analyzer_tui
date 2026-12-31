//! Restore points: snapshots of unit-file states under the user's config dir.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::config;
use crate::file;
use crate::i18n;
use crate::process;

const DATE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct Backup {
    pub timestamp: String,
    pub name: String,
    pub services: BTreeMap<String, String>,
    pub path: PathBuf,
}

#[derive(Debug, Deserialize, Serialize)]
struct BackupFile {
    timestamp: String,
    name: String,
    services: BTreeMap<String, String>,
}

fn dir() -> Option<PathBuf> {
    config::app_dir().map(|dir| dir.join("backups"))
}

fn dirs() -> Vec<PathBuf> {
    [config::app_dir(), config::legacy_app_dir()]
        .into_iter()
        .flatten()
        .map(|dir| dir.join("backups"))
        .collect()
}

pub fn list() -> Result<Vec<Backup>, String> {
    list_in(&dirs())
}

fn list_in(dirs: &[PathBuf]) -> Result<Vec<Backup>, String> {
    let mut backups = Vec::new();
    for dir in dirs {
        let listing = match fs::read_dir(dir) {
            Ok(listing) => listing,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => {
                return Err(i18n::fill(
                    i18n::t("err_read_path"),
                    &[&dir.display().to_string(), &err.to_string()],
                ));
            }
        };
        for item in listing.flatten() {
            let path = item.path();
            let is_backup = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("backup_") && name.ends_with(".json"));
            if !is_backup {
                continue;
            }

            if let Ok(contents) = fs::read_to_string(&path)
                && let Ok(file) = serde_json::from_str::<BackupFile>(&contents)
            {
                backups.push(Backup {
                    timestamp: file.timestamp,
                    name: file.name,
                    services: file.services,
                    path,
                });
            }
        }
    }

    backups.sort_by(|a, b| {
        b.timestamp
            .cmp(&a.timestamp)
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(backups)
}

pub fn create(services: BTreeMap<String, String>) -> Result<Backup, String> {
    let dir = dir().ok_or_else(|| i18n::t("err_no_config_dir").to_string())?;
    create_in(&dir, services)
}

fn create_in(dir: &Path, services: BTreeMap<String, String>) -> Result<Backup, String> {
    fs::create_dir_all(dir).map_err(|err| {
        i18n::fill(
            i18n::t("err_create_dir"),
            &[&dir.display().to_string(), &err.to_string()],
        )
    })?;

    let (timestamp, pretty) = now();
    let name = i18n::fill(i18n::t("restore_point_name"), &[&pretty]);
    let path = file::unique_path(dir, &format!("backup_{timestamp}"), "json");

    let backup_file = BackupFile {
        timestamp: timestamp.clone(),
        name: name.clone(),
        services: services.clone(),
    };
    let json = serde_json::to_string_pretty(&backup_file)
        .map_err(|err| i18n::fill(i18n::t("err_encode_backup"), &[&err.to_string()]))?;
    file::write_atomic(&path, json.as_bytes()).map_err(|err| {
        i18n::fill(
            i18n::t("err_write_path"),
            &[&path.display().to_string(), &err.to_string()],
        )
    })?;

    Ok(Backup {
        timestamp,
        name,
        services,
        path,
    })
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

fn now() -> (String, String) {
    const FORMAT: &str = "+%Y-%m-%d_%H-%M-%S|%d.%m.%Y %H:%M:%S";

    let mut command = Command::new("date");
    command.arg(FORMAT);
    if let Ok(output) = process::output(command, None, DATE_TIMEOUT)
        && output.status.success()
    {
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if let Some((stamp, pretty)) = text.split_once('|') {
            return (stamp.to_string(), pretty.to_string());
        }
    }

    let fallback = format!(
        "{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_secs())
    );
    (fallback.clone(), fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_file_round_trips_through_json() {
        let mut services = BTreeMap::new();
        services.insert("sshd.service".to_string(), "enabled".to_string());
        services.insert("cups.service".to_string(), "disabled".to_string());

        let file = BackupFile {
            timestamp: "2026-01-01_00-00-00".to_string(),
            name: "Restore point 01.01.2026 00:00:00".to_string(),
            services,
        };

        let json = serde_json::to_string_pretty(&file).expect("encode");
        let parsed: BackupFile = serde_json::from_str(&json).expect("decode");

        assert_eq!(parsed.timestamp, "2026-01-01_00-00-00");
        assert_eq!(
            parsed.services.get("sshd.service").map(String::as_str),
            Some("enabled")
        );
    }

    #[test]
    fn restore_point_name_uses_the_translated_template() {
        let name = i18n::fill(i18n::t("restore_point_name"), &["19.12.2026 10:00:00"]);
        assert_eq!(name, "Restore Point (19.12.2026 10:00:00)");
    }

    #[test]
    fn now_returns_two_non_empty_parts() {
        let (stamp, pretty) = now();
        assert!(!stamp.is_empty());
        assert!(!pretty.is_empty());
    }

    #[test]
    fn two_backups_in_the_same_second_do_not_overwrite_each_other() {
        let dir = std::env::temp_dir().join("opencode-backups-unique");
        let _ = fs::remove_dir_all(&dir);
        let services = BTreeMap::from([("cups.service".to_string(), "disabled".to_string())]);

        let first = create_in(&dir, services.clone()).expect("first backup");
        let second = create_in(&dir, services).expect("second backup");

        assert_ne!(first.path, second.path);
        assert!(first.path.exists());
        assert!(second.path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_merges_the_primary_and_legacy_directories() {
        let root = std::env::temp_dir().join("opencode-backups-merge");
        let _ = fs::remove_dir_all(&root);
        let primary = root.join("bootfn-tui/backups");
        let legacy = root.join("linux-boot-analyzer-tui/backups");
        fs::create_dir_all(&primary).expect("create primary");
        fs::create_dir_all(&legacy).expect("create legacy");

        let write_backup = |path: &Path, timestamp: &str, name: &str| {
            let file = BackupFile {
                timestamp: timestamp.to_string(),
                name: name.to_string(),
                services: BTreeMap::from([("cups.service".to_string(), "disabled".to_string())]),
            };
            fs::write(path, serde_json::to_string(&file).expect("encode backup"))
                .expect("write backup");
        };
        write_backup(
            &legacy.join("backup_2026-01-01_10-00-00.json"),
            "2026-01-01_10-00-00",
            "Old",
        );
        write_backup(
            &primary.join("backup_2026-01-02_10-00-00.json"),
            "2026-01-02_10-00-00",
            "New",
        );
        fs::write(primary.join("not-a-backup.txt"), "x").expect("write stray");

        let listed = list_in(&[primary.clone(), legacy.clone()]).expect("list backups");

        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].name, "New");
        assert_eq!(listed[1].name, "Old");
        assert_eq!(
            listed[1].path,
            legacy.join("backup_2026-01-01_10-00-00.json")
        );

        let listed = list_in(std::slice::from_ref(&legacy)).expect("list legacy only");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "Old");

        let missing_primary = root.join("missing/bootfn-tui");
        let listed =
            list_in(&[missing_primary, legacy.clone()]).expect("list with missing primary");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "Old");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn list_is_deterministic_for_equal_timestamps_and_skips_broken_files() {
        let dir = std::env::temp_dir().join("opencode-backups-tie");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        let file = BackupFile {
            timestamp: "2026-01-01_00-00-00".to_string(),
            name: "Same".to_string(),
            services: BTreeMap::new(),
        };
        let json = serde_json::to_string(&file).expect("encode");
        fs::write(dir.join("backup_b.json"), &json).expect("write b");
        fs::write(dir.join("backup_a.json"), &json).expect("write a");
        fs::write(dir.join("backup_broken.json"), "{ bad").expect("write broken");

        let listed = list_in(std::slice::from_ref(&dir)).expect("list backups");

        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].path, dir.join("backup_a.json"));
        assert_eq!(listed[1].path, dir.join("backup_b.json"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_writes_only_the_given_directory() {
        let root = std::env::temp_dir().join("opencode-backups-write");
        let _ = fs::remove_dir_all(&root);
        let primary = root.join("primary");
        let legacy = root.join("legacy");
        fs::create_dir_all(&legacy).expect("create legacy");
        fs::write(legacy.join("keep.json"), "keep").expect("write legacy");

        let created = create_in(&primary, BTreeMap::new()).expect("create backup");

        assert!(created.path.starts_with(&primary));
        assert_eq!(
            fs::read_to_string(legacy.join("keep.json")).expect("read legacy"),
            "keep"
        );
        assert_eq!(fs::read_dir(&legacy).expect("read legacy dir").count(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn removing_a_backup_moves_it_to_trash() {
        let root = std::env::temp_dir().join("opencode-backups-remove");
        let _ = fs::remove_dir_all(&root);
        let backups = root.join("backups");
        let trash = root.join("trash");
        fs::create_dir_all(&backups).expect("create backups");
        let path = backups.join("backup_2026-01-01_00-00-00.json");
        fs::write(&path, "{}").expect("write backup");

        let moved = remove_to(&path, &trash).expect("remove backup");

        assert!(!path.exists());
        assert_eq!(moved, trash.join("backup_2026-01-01_00-00-00.json"));
        assert!(moved.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unique_backup_names_get_a_counter_on_a_clash() {
        let dir = std::env::temp_dir().join("opencode-backups-clash");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        fs::write(dir.join("backup_2026-01-01_00-00-00.json"), "{}").expect("write");

        assert_eq!(
            file::unique_path(&dir, "backup_2026-01-01_00-00-00", "json"),
            dir.join("backup_2026-01-01_00-00-00-1.json")
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
