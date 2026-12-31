//! User-created profiles: one JSON file per profile under the app's config
//! directory, in the Python application's own format.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config;
use crate::file;
use crate::i18n;

pub const CANDIDATES: [(&str, &str); 9] = [
    ("cups.service", "cups_service_desc"),
    ("cups-browsed.service", "cups_browsed_desc"),
    ("bluetooth.service", "bluetooth_desc"),
    ("docker.service", "docker_desc"),
    ("postgresql.service", "postgresql_desc"),
    ("mysql.service", "mysql_desc"),
    ("ssh.service", "ssh_desc"),
    ("avahi-daemon.service", "avahi_desc"),
    ("ModemManager.service", "modem_desc"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleChoice {
    Skip,
    Enable,
    Disable,
}

impl RuleChoice {
    pub fn next(self) -> Self {
        match self {
            RuleChoice::Skip => RuleChoice::Enable,
            RuleChoice::Enable => RuleChoice::Disable,
            RuleChoice::Disable => RuleChoice::Skip,
        }
    }

    pub fn action(self) -> Option<&'static str> {
        match self {
            RuleChoice::Skip => None,
            RuleChoice::Enable => Some("enable"),
            RuleChoice::Disable => Some("disable"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomProfile {
    pub name: String,
    pub services: BTreeMap<String, String>,
    pub path: PathBuf,
}

impl CustomProfile {
    pub fn selections(&self) -> (Vec<String>, Vec<String>) {
        selections_of(&self.services)
    }
}

#[derive(Debug, Deserialize, Serialize)]
struct ProfileFile {
    name: String,
    #[serde(default)]
    services: BTreeMap<String, String>,
}

fn dir() -> Option<PathBuf> {
    config::app_dir().map(|dir| dir.join("profiles"))
}

fn dirs() -> Vec<PathBuf> {
    [config::app_dir(), config::legacy_app_dir()]
        .into_iter()
        .flatten()
        .map(|dir| dir.join("profiles"))
        .collect()
}

pub fn list() -> Result<Vec<CustomProfile>, String> {
    list_in(&dirs())
}

pub fn save(name: &str, services: &BTreeMap<String, String>) -> Result<PathBuf, String> {
    let dir = dir().ok_or_else(|| i18n::t("err_no_config_dir").to_string())?;
    save_in(&dir, name, services)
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

pub fn selections_of(services: &BTreeMap<String, String>) -> (Vec<String>, Vec<String>) {
    let mut enable = Vec::new();
    let mut disable = Vec::new();
    for (name, action) in services {
        match action.as_str() {
            "enable" => enable.push(name.clone()),
            "disable" => disable.push(name.clone()),
            _ => {}
        }
    }
    (enable, disable)
}

pub fn form_rules(choices: &[RuleChoice]) -> BTreeMap<String, String> {
    CANDIDATES
        .iter()
        .zip(choices)
        .filter_map(|((unit, _), choice)| {
            choice
                .action()
                .map(|action| ((*unit).to_string(), action.to_string()))
        })
        .collect()
}

fn list_in(dirs: &[PathBuf]) -> Result<Vec<CustomProfile>, String> {
    let mut profiles = Vec::new();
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
            let is_json = path
                .extension()
                .is_some_and(|extension| extension == "json");
            if !is_json {
                continue;
            }

            if let Ok(contents) = fs::read_to_string(&path)
                && let Ok(file) = serde_json::from_str::<ProfileFile>(&contents)
            {
                profiles.push(CustomProfile {
                    name: file.name,
                    services: file.services,
                    path,
                });
            }
        }
    }

    profiles.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(profiles)
}

fn save_in(dir: &Path, name: &str, services: &BTreeMap<String, String>) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|err| {
        i18n::fill(
            i18n::t("err_create_dir"),
            &[&dir.display().to_string(), &err.to_string()],
        )
    })?;

    let path = unique_path(dir, name);
    let file = ProfileFile {
        name: name.to_string(),
        services: services.clone(),
    };
    let mut contents = serde_json::to_string_pretty(&file)
        .map_err(|err| i18n::fill(i18n::t("err_write_profile"), &[&err.to_string()]))?;
    contents.push('\n');

    file::write_atomic(&path, contents.as_bytes()).map_err(|err| {
        i18n::fill(
            i18n::t("err_write_path"),
            &[&path.display().to_string(), &err.to_string()],
        )
    })?;
    Ok(path)
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let slug: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    let slug = slug.to_lowercase();
    let slug = if slug.is_empty() {
        "custom".to_string()
    } else {
        slug
    };

    let mut path = dir.join(format!("{slug}.json"));
    let mut counter = 1;
    while path.exists() {
        path = dir.join(format!("{slug}-{counter}.json"));
        counter += 1;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(case: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("opencode-custom-profiles-{case}"));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn rules(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(unit, action)| ((*unit).to_string(), (*action).to_string()))
            .collect()
    }

    #[test]
    fn a_saved_profile_is_listed_again() {
        let dir = temp_dir("roundtrip");
        let services = rules(&[("cups.service", "disable"), ("ssh.service", "enable")]);

        let path = save_in(&dir, "My Profile", &services).expect("save must succeed");
        let listed = list_in(std::slice::from_ref(&dir)).expect("list must succeed");
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "My Profile");
        assert_eq!(listed[0].services, services);
        assert_eq!(listed[0].path, path);
    }

    #[test]
    fn a_missing_directory_has_no_profiles() {
        let dir = temp_dir("missing");
        assert_eq!(
            list_in(std::slice::from_ref(&dir))
                .expect("list must succeed")
                .len(),
            0
        );
    }

    #[test]
    fn a_broken_file_is_skipped() {
        let dir = temp_dir("broken");
        fs::create_dir_all(&dir).expect("create");
        fs::write(dir.join("good.json"), r#"{"name": "Good", "services": {}}"#).expect("write");
        fs::write(dir.join("bad.json"), "{ not json").expect("write");
        fs::write(dir.join("notes.txt"), "ignore me").expect("write");

        let listed = list_in(std::slice::from_ref(&dir)).expect("list must succeed");
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "Good");
    }

    #[test]
    fn profiles_are_ordered_by_name() {
        let dir = temp_dir("order");
        save_in(&dir, "b profile", &BTreeMap::new()).expect("save");
        save_in(&dir, "A profile", &BTreeMap::new()).expect("save");

        let listed = list_in(std::slice::from_ref(&dir)).expect("list must succeed");
        let _ = fs::remove_dir_all(&dir);

        let names: Vec<&str> = listed.iter().map(|profile| profile.name.as_str()).collect();
        assert_eq!(names, ["A profile", "b profile"]);
    }

    #[test]
    fn a_name_clash_gets_a_counter() {
        let dir = temp_dir("clash");
        save_in(&dir, "Same", &BTreeMap::new()).expect("save");
        let second = save_in(&dir, "Same", &BTreeMap::new()).expect("save");

        let listed = list_in(std::slice::from_ref(&dir)).expect("list must succeed");
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(listed.len(), 2);
        assert_eq!(
            second.file_name().and_then(|name| name.to_str()),
            Some("same-1.json")
        );
    }

    #[test]
    fn unique_path_slugifies_the_name() {
        let dir = Path::new("/nonexistent-profiles-dir");
        assert_eq!(unique_path(dir, "My Profile!"), dir.join("myprofile.json"));
        assert_eq!(unique_path(dir, "a b/c"), dir.join("abc.json"));
        assert_eq!(unique_path(dir, "!!!"), dir.join("custom.json"));
    }

    #[test]
    fn selections_split_both_directions() {
        let services = rules(&[("a.service", "disable"), ("b.service", "enable")]);
        let (enable, disable) = selections_of(&services);
        assert_eq!(enable, ["b.service"]);
        assert_eq!(disable, ["a.service"]);
    }

    #[test]
    fn removing_a_profile_moves_it_to_trash() {
        let dir = temp_dir("remove");
        let trash = dir.join("trash");
        let path = save_in(&dir, "Mine", &BTreeMap::new()).expect("save");

        let moved = remove_to(&path, &trash).expect("remove must succeed");

        assert!(!path.exists());
        assert_eq!(moved, trash.join("mine.json"));
        assert!(moved.exists());
        assert_eq!(
            list_in(std::slice::from_ref(&dir))
                .expect("list must succeed")
                .len(),
            0
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_merges_primary_and_legacy_directories() {
        let root = std::env::temp_dir().join("opencode-custom-profiles-merge");
        let _ = fs::remove_dir_all(&root);
        let primary = root.join("bootfn-tui/profiles");
        let legacy = root.join("linux-boot-analyzer-tui/profiles");
        fs::create_dir_all(&primary).expect("create primary");
        fs::create_dir_all(&legacy).expect("create legacy");
        fs::write(
            primary.join("alpha.json"),
            r#"{"name": "Alpha", "services": {"cups.service": "enable"}}"#,
        )
        .expect("write primary");
        fs::write(
            legacy.join("zeta.json"),
            r#"{"name": "Zeta", "services": {"cups.service": "disable"}}"#,
        )
        .expect("write legacy");

        let listed = list_in(&[primary.clone(), legacy.clone()]).expect("list must succeed");

        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].name, "Alpha");
        assert_eq!(listed[0].path, primary.join("alpha.json"));
        assert_eq!(listed[1].name, "Zeta");
        assert_eq!(listed[1].path, legacy.join("zeta.json"));

        let legacy_only = list_in(std::slice::from_ref(&legacy)).expect("list legacy only");
        assert_eq!(legacy_only.len(), 1);
        assert_eq!(legacy_only[0].name, "Zeta");

        let missing_primary = root.join("missing/bootfn-tui");
        let with_missing_primary =
            list_in(&[missing_primary, legacy.clone()]).expect("list with missing primary");
        assert_eq!(with_missing_primary.len(), 1);
        assert_eq!(with_missing_primary[0].name, "Zeta");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn duplicate_names_keep_both_profiles_in_path_order() {
        let root = std::env::temp_dir().join("opencode-custom-profiles-duplicate");
        let _ = fs::remove_dir_all(&root);
        let primary = root.join("bootfn-tui/profiles");
        let legacy = root.join("linux-boot-analyzer-tui/profiles");
        fs::create_dir_all(&primary).expect("create primary");
        fs::create_dir_all(&legacy).expect("create legacy");
        let contents = r#"{"name": "Same", "services": {"cups.service": "enable"}}"#;
        fs::write(primary.join("same.json"), contents).expect("write primary");
        fs::write(legacy.join("same.json"), contents).expect("write legacy");

        let listed = list_in(&[primary.clone(), legacy.clone()]).expect("list");

        let mut expected = vec![primary.join("same.json"), legacy.join("same.json")];
        expected.sort();
        let actual: Vec<_> = listed.iter().map(|profile| profile.path.clone()).collect();
        assert_eq!(actual, expected);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn save_writes_only_the_given_directory() {
        let root = std::env::temp_dir().join("opencode-custom-profiles-write");
        let _ = fs::remove_dir_all(&root);
        let primary = root.join("primary");
        let legacy = root.join("legacy");
        fs::create_dir_all(&legacy).expect("create legacy");
        fs::write(legacy.join("keep.json"), "keep").expect("write legacy");

        let path = save_in(&primary, "New", &BTreeMap::new()).expect("save");

        assert!(path.starts_with(&primary));
        assert_eq!(
            fs::read_to_string(legacy.join("keep.json")).expect("read legacy"),
            "keep"
        );
        assert_eq!(fs::read_dir(&legacy).expect("read legacy dir").count(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn form_rules_only_include_chosen_services() {
        let mut choices = vec![RuleChoice::Skip; CANDIDATES.len()];
        choices[0] = RuleChoice::Enable;
        choices[2] = RuleChoice::Disable;

        let rules = form_rules(&choices);

        assert_eq!(rules.len(), 2);
        assert_eq!(
            rules.get("cups.service").map(String::as_str),
            Some("enable")
        );
        assert_eq!(
            rules.get("bluetooth.service").map(String::as_str),
            Some("disable")
        );
        assert!(!rules.contains_key("ModemManager.service"));
    }

    #[test]
    fn rule_choices_cycle_through_every_state() {
        let mut choice = RuleChoice::Skip;
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen.push(choice);
            choice = choice.next();
        }
        assert_eq!(
            seen,
            [RuleChoice::Skip, RuleChoice::Enable, RuleChoice::Disable]
        );
        assert_eq!(choice, RuleChoice::Skip);
    }
}
