//! Ready-made optimization profiles, ported from `profiles_data.json`.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::i18n::{self, Lang};

const PROFILES_JSON: &str = include_str!("../assets/profiles_data.json");

#[derive(Debug, Clone, Deserialize)]
pub struct Profile {
    pub name_tr: String,
    pub name_en: String,
    pub description_tr: String,
    pub description_en: String,
    pub services: HashMap<String, String>,
}

impl Profile {
    pub fn name(&self) -> &str {
        localized(&self.name_tr, &self.name_en)
    }

    pub fn description(&self) -> &str {
        localized(&self.description_tr, &self.description_en)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Label {
    pub tr: String,
    pub en: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProfilesData {
    pub profiles: HashMap<String, Profile>,
    #[serde(default)]
    pub safe_to_disable_services: Vec<String>,
    #[serde(default)]
    pub labels: HashMap<String, Label>,
}

fn localized<'a>(tr: &'a str, en: &'a str) -> &'a str {
    match i18n::lang() {
        Lang::En => {
            if en.is_empty() {
                tr
            } else {
                en
            }
        }
        Lang::Tr => {
            if tr.is_empty() {
                en
            } else {
                tr
            }
        }
    }
}

static DATA: LazyLock<ProfilesData> =
    LazyLock::new(|| serde_json::from_str(PROFILES_JSON).unwrap_or_default());

pub fn data() -> &'static ProfilesData {
    &DATA
}

pub fn ids() -> Vec<&'static str> {
    let mut ids: Vec<&'static str> = data().profiles.keys().map(String::as_str).collect();
    ids.sort_unstable();
    ids
}

pub fn selections(profile_id: &str) -> (Vec<String>, Vec<String>) {
    let Some(profile) = data().profiles.get(profile_id) else {
        return (Vec::new(), Vec::new());
    };

    let mut enable = Vec::new();
    let mut disable = Vec::new();
    for (name, action) in &profile.services {
        if action == "enable" {
            enable.push(name.clone());
        } else if action == "disable" {
            disable.push(name.clone());
        }
    }
    enable.sort();
    disable.sort();

    (enable, disable)
}

pub fn is_enabled(state: &str) -> bool {
    matches!(
        state,
        "enabled" | "enabled-runtime" | "linked" | "linked-runtime" | "alias"
    )
}

pub fn is_disabled(state: &str) -> bool {
    matches!(
        state,
        "disabled" | "static" | "indirect" | "masked" | "masked-runtime"
    )
}

pub fn checklist(profile_id: &str) -> Vec<(bool, &'static str)> {
    let Some(profile) = data().profiles.get(profile_id) else {
        return Vec::new();
    };
    checklist_of(profile.services.iter())
}

pub fn checklist_of<'a>(
    services: impl Iterator<Item = (&'a String, &'a String)>,
) -> Vec<(bool, &'a str)> {
    let mut items: Vec<(bool, &'a str)> = services
        .filter_map(|(name, action)| match action.as_str() {
            "enable" => Some((true, friendly_name(name))),
            "disable" => Some((false, friendly_name(name))),
            _ => None,
        })
        .collect();

    items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    // Profiles may list several unit names for the same feature (ssh and
    // sshd); after sorting, identical rules sit next to each other.
    items.dedup();
    items
}

fn friendly_name(name: &str) -> &str {
    if let Some(label) = data().labels.get(name) {
        return localized(&label.tr, &label.en);
    }
    if let Some(key) = fallback_label_key(name) {
        return i18n::t(key);
    }
    name
}

fn fallback_label_key(name: &str) -> Option<&'static str> {
    match name {
        "avahi-daemon.service" => Some("avahi_desc"),
        "ModemManager.service" => Some("modem_desc"),
        "NetworkManager-wait-online.service" => Some("nm_wait_online_desc"),
        "sshd.service" => Some("ssh_desc"),
        _ => None,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub enable: Vec<String>,
    pub start: Vec<String>,
    pub disable: Vec<String>,
    pub stop: Vec<String>,
    pub unmask: Vec<String>,
    pub mask: Vec<String>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.enable.is_empty()
            && self.start.is_empty()
            && self.disable.is_empty()
            && self.stop.is_empty()
            && self.unmask.is_empty()
            && self.mask.is_empty()
    }

    pub fn summary(&self) -> String {
        let mut parts = vec![
            format!("{} {}", i18n::t("tui_plan_enable"), self.enable.len()),
            format!("{} {}", i18n::t("tui_plan_start"), self.start.len()),
            format!("{} {}", i18n::t("tui_plan_disable"), self.disable.len()),
            format!("{} {}", i18n::t("tui_plan_stop"), self.stop.len()),
        ];
        if !self.unmask.is_empty() {
            parts.push(format!(
                "{} {}",
                i18n::t("tui_plan_unmask"),
                self.unmask.len()
            ));
        }
        if !self.mask.is_empty() {
            parts.push(format!("{} {}", i18n::t("tui_plan_mask"), self.mask.len()));
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_are_loaded() {
        let data = data();
        assert!(data.profiles.contains_key("minimum"));
        assert!(!data.safe_to_disable_services.is_empty());
    }

    #[test]
    fn profile_ids_are_sorted() {
        let ids = ids();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(ids, sorted);
        assert!(!ids.is_empty());
    }

    #[test]
    fn selections_split_enable_and_disable() {
        let (enable, disable) = selections("minimum");
        assert!(!enable.is_empty() || !disable.is_empty());
        let profile = &data().profiles["minimum"];
        for name in enable.iter().chain(disable.iter()) {
            assert!(profile.services.contains_key(name));
        }
    }

    #[test]
    fn profiles_have_localized_names_and_descriptions() {
        for id in ids() {
            let profile = &data().profiles[id];
            assert!(!profile.name_tr.is_empty(), "missing Turkish name for {id}");
            assert!(!profile.name_en.is_empty(), "missing English name for {id}");
            assert!(
                !profile.description_tr.is_empty(),
                "missing Turkish description for {id}"
            );
            assert!(
                !profile.description_en.is_empty(),
                "missing English description for {id}"
            );
            assert!(!profile.name().is_empty());
            assert!(!profile.description().is_empty());
        }
    }

    #[test]
    fn empty_plan_is_reported_as_empty() {
        let plan = Plan::default();
        assert!(plan.is_empty());
        assert!(plan.summary().contains("enable 0"));
        assert!(!plan.summary().contains("unmask"));
        assert!(!plan.summary().contains("mask"));
    }

    #[test]
    fn linked_and_alias_units_count_as_enabled() {
        for state in [
            "enabled",
            "enabled-runtime",
            "linked",
            "linked-runtime",
            "alias",
        ] {
            assert!(is_enabled(state), "{state}");
        }
        for state in [
            "disabled",
            "static",
            "indirect",
            "masked",
            "masked-runtime",
            "unknown",
        ] {
            assert!(!is_enabled(state), "{state}");
        }
    }

    #[test]
    fn plan_summary_includes_mask_steps_when_present() {
        let plan = Plan {
            unmask: vec!["a.service".to_string()],
            mask: vec!["b.service".to_string()],
            ..Plan::default()
        };
        assert!(!plan.is_empty());
        let summary = plan.summary();
        assert!(summary.contains("unmask 1"), "{summary}");
        assert!(summary.contains("mask 1"), "{summary}");
    }

    #[test]
    fn checklist_uses_friendly_names_and_lists_enables_first() {
        let items = checklist("minimum");
        assert!(!items.is_empty());

        assert!(
            items
                .iter()
                .any(|(enable, label)| !enable && *label == "Bluetooth Support"),
            "items: {items:?}"
        );

        let first_disable = items.iter().position(|(enable, _)| !enable);
        if let Some(index) = first_disable {
            assert!(items[..index].iter().all(|(enable, _)| *enable));
        }
    }

    #[test]
    fn checklist_deduplicates_shared_labels_and_labels_missing_units() {
        let items = checklist("developer");
        let labels: Vec<&str> = items.iter().map(|(_, label)| *label).collect();

        assert_eq!(
            labels
                .iter()
                .filter(|label| **label == "SSH Remote Access")
                .count(),
            1,
            "labels: {labels:?}"
        );
        assert!(
            labels.contains(&"Local Network Discovery (Avahi)"),
            "{labels:?}"
        );
        assert!(labels.contains(&"Cellular Modem Controller"), "{labels:?}");
        assert!(labels.contains(&"Wait for Network Online"), "{labels:?}");
        assert!(!labels.contains(&"avahi-daemon.service"), "{labels:?}");
        assert!(!labels.contains(&"ModemManager.service"), "{labels:?}");
        assert!(
            !labels.contains(&"NetworkManager-wait-online.service"),
            "{labels:?}"
        );
    }

    #[test]
    fn missing_label_translations_are_turkish_too() {
        assert_eq!(
            i18n::translation(Lang::Tr, "nm_wait_online_desc"),
            "Ağ Bağlantısını Bekleme"
        );
    }

    #[test]
    fn unknown_profile_has_an_empty_checklist() {
        assert!(checklist("does-not-exist").is_empty());
    }

    #[test]
    fn checklist_skips_unknown_actions() {
        let services = [
            ("cups.service".to_string(), "enable".to_string()),
            ("ssh.service".to_string(), "disable".to_string()),
            ("mystery.service".to_string(), "unmask".to_string()),
        ];
        let items = checklist_of(services.iter().map(|(name, action)| (name, action)));

        assert_eq!(items.len(), 2);
        assert!(
            items.iter().all(|(_, label)| *label != "mystery.service"),
            "{items:?}"
        );
    }
}
