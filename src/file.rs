//! Small filesystem helpers: atomic writes and unique file names.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

// A crash or power loss must not leave a half-written config, profile or
// backup behind: write a sibling temp file, flush it, and rename it into place.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".{name}.tmp.{}.{counter}", std::process::id()));

    let result = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        if let Ok(directory) = fs::File::open(parent) {
            let _ = directory.sync_all();
        }
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

// Adds a counter suffix when the preferred name is already taken.
pub fn unique_path(dir: &Path, stem: &str, extension: &str) -> PathBuf {
    let mut path = dir.join(format!("{stem}.{extension}"));
    let mut counter = 1;
    while path.exists() {
        path = dir.join(format!("{stem}-{counter}.{extension}"));
        counter += 1;
    }
    path
}

fn unique_file_path(dir: &Path, file_name: &str) -> PathBuf {
    let mut path = dir.join(file_name);
    let (stem, extension) = match file_name.rsplit_once('.') {
        Some((stem, extension)) => (stem, Some(extension)),
        None => (file_name, None),
    };
    let mut counter = 1;
    while path.exists() {
        let candidate = match extension {
            Some(extension) => format!("{stem}-{counter}.{extension}"),
            None => format!("{stem}-{counter}"),
        };
        path = dir.join(candidate);
        counter += 1;
    }
    path
}

// Moves a file into a trash directory instead of deleting it, keeping the
// original name and adding a counter on a clash.
pub fn move_to_trash(path: &Path, trash_dir: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(trash_dir)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let target = unique_file_path(trash_dir, file_name);
    if fs::rename(path, &target).is_err() {
        if let Err(copy_err) = fs::copy(path, &target) {
            let _ = fs::remove_file(&target);
            return Err(copy_err);
        }
        if let Err(remove_err) = fs::remove_file(path) {
            let _ = fs::remove_file(&target);
            return Err(remove_err);
        }
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(case: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("opencode-file-{case}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn write_atomic_replaces_the_file_and_leaves_no_temp_file() {
        let dir = temp_dir("atomic");
        let path = dir.join("config.json");

        write_atomic(&path, b"first").expect("first write");
        write_atomic(&path, b"second").expect("second write");

        assert_eq!(fs::read_to_string(&path).expect("read"), "second");
        let entries: Vec<String> = fs::read_dir(&dir)
            .expect("read dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, ["config.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_removes_the_temp_file_when_the_rename_fails() {
        let dir = temp_dir("rename-fail");
        let target = dir.join("target");
        fs::create_dir(&target).expect("create target dir");

        write_atomic(&target, b"data").expect_err("renaming onto a directory must fail");

        let entries: Vec<String> = fs::read_dir(&dir)
            .expect("read dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, ["target"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn move_to_trash_keeps_the_file_and_avoids_name_clashes() {
        let dir = temp_dir("trash");
        let trash = dir.join("trash");
        let first = dir.join("backup.json");
        let second = dir.join("backup.json");
        fs::write(&first, "first").expect("write first");

        let moved = move_to_trash(&first, &trash).expect("move first");
        assert!(!first.exists());
        assert_eq!(moved, trash.join("backup.json"));
        assert_eq!(fs::read_to_string(&moved).expect("read"), "first");

        fs::write(&second, "second").expect("write second");
        let moved_second = move_to_trash(&second, &trash).expect("move second");
        assert_eq!(moved_second, trash.join("backup-1.json"));
        assert_eq!(fs::read_to_string(&moved_second).expect("read"), "second");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn move_to_trash_reports_a_missing_file_without_leaving_a_copy() {
        let dir = temp_dir("trash-missing");
        let trash = dir.join("trash");

        let error =
            move_to_trash(&dir.join("missing.json"), &trash).expect_err("a missing file must fail");

        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(fs::read_dir(&trash).expect("trash dir").next().is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_path_adds_a_counter_on_a_clash() {
        let dir = temp_dir("unique");
        fs::write(dir.join("backup.json"), "{}").expect("write");

        assert_eq!(
            unique_path(&dir, "backup", "json"),
            dir.join("backup-1.json")
        );
        assert_eq!(unique_path(&dir, "other", "json"), dir.join("other.json"));
        let _ = fs::remove_dir_all(&dir);
    }
}
