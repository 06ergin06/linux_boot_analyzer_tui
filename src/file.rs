//! Small filesystem helpers: atomic writes and unique file names.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

// A crash or power loss must not leave a half-written config, profile or
// backup behind: write a sibling temp file first and rename it into place.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".{name}.tmp.{}.{counter}", std::process::id()));

    fs::write(&temp, contents)?;
    if let Err(err) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    Ok(())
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
