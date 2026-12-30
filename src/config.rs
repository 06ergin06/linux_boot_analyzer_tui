//! Resolves the XDG config directory without falling back to the working directory.

use std::ffi::OsStr;
use std::path::PathBuf;

pub fn base_dir() -> Option<PathBuf> {
    base_dir_from(
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::home_dir(),
    )
}

fn base_dir_from(xdg: Option<&OsStr>, home: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(xdg) = xdg {
        let path = PathBuf::from(xdg);
        if !path.as_os_str().is_empty() && path.is_absolute() {
            return Some(path);
        }
    }
    home.map(|home| home.join(".config"))
}

pub fn app_dir() -> Option<PathBuf> {
    base_dir().map(|base| base.join("linux-boot-analyzer-tui"))
}

pub fn autostart_dir() -> Option<PathBuf> {
    base_dir().map(|base| base.join("autostart"))
}

pub fn state_dir() -> Option<PathBuf> {
    state_dir_from(
        std::env::var_os("XDG_STATE_HOME").as_deref(),
        std::env::home_dir(),
    )
}

fn state_dir_from(xdg: Option<&OsStr>, home: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(xdg) = xdg {
        let path = PathBuf::from(xdg);
        if !path.as_os_str().is_empty() && path.is_absolute() {
            return Some(path);
        }
    }
    home.map(|home| home.join(".local/state"))
}

pub fn reports_dir() -> Option<PathBuf> {
    state_dir().map(|base| base.join("linux-boot-analyzer-tui").join("reports"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_xdg_config_home_wins() {
        assert_eq!(
            base_dir_from(
                Some(OsStr::new("/tmp/xdg")),
                Some(PathBuf::from("/home/user"))
            ),
            Some(PathBuf::from("/tmp/xdg"))
        );
    }

    #[test]
    fn empty_or_relative_xdg_falls_back_to_home() {
        for xdg in [OsStr::new(""), OsStr::new("relative")] {
            assert_eq!(
                base_dir_from(Some(xdg), Some(PathBuf::from("/home/user"))),
                Some(PathBuf::from("/home/user/.config"))
            );
        }
    }

    #[test]
    fn missing_home_and_xdg_yields_none() {
        assert_eq!(base_dir_from(None, None), None);
    }

    #[test]
    fn state_dir_prefers_an_absolute_xdg_state_home() {
        assert_eq!(
            state_dir_from(
                Some(OsStr::new("/tmp/state")),
                Some(PathBuf::from("/home/user"))
            ),
            Some(PathBuf::from("/tmp/state"))
        );
        assert_eq!(
            state_dir_from(
                Some(OsStr::new("relative")),
                Some(PathBuf::from("/home/user"))
            ),
            Some(PathBuf::from("/home/user/.local/state"))
        );
        assert_eq!(state_dir_from(None, None), None);
    }
}
