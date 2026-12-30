//! Filters and sort order for the Services tab.

use crate::i18n;
use crate::service_db::{self, ServiceType};
use crate::system::Service;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusFilter {
    All,
    Active,
    Inactive,
    Disabled,
    Masked,
}

impl StatusFilter {
    pub const ALL: [StatusFilter; 5] = [
        StatusFilter::All,
        StatusFilter::Active,
        StatusFilter::Inactive,
        StatusFilter::Disabled,
        StatusFilter::Masked,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StatusFilter::All => i18n::t("filter_all"),
            StatusFilter::Active => i18n::t("filter_active"),
            StatusFilter::Inactive => i18n::t("filter_inactive"),
            StatusFilter::Disabled => i18n::t("filter_disabled"),
            StatusFilter::Masked => i18n::t("filter_masked"),
        }
    }

    pub fn next(self) -> Self {
        let index = Self::ALL
            .iter()
            .position(|filter| *filter == self)
            .unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    pub fn matches(self, service: &Service) -> bool {
        match self {
            StatusFilter::All => true,
            StatusFilter::Active => service.active == "active",
            StatusFilter::Inactive => service.active == "inactive",
            StatusFilter::Disabled => service.enabled == "disabled" || service.sub == "disabled",
            StatusFilter::Masked => {
                matches!(service.enabled.as_str(), "masked" | "masked-runtime")
                    || matches!(service.sub.as_str(), "masked" | "masked-runtime")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceTypeFilter {
    All,
    Suggestion,
    Critical,
    Required,
}

impl ServiceTypeFilter {
    pub const ALL: [ServiceTypeFilter; 4] = [
        ServiceTypeFilter::All,
        ServiceTypeFilter::Suggestion,
        ServiceTypeFilter::Critical,
        ServiceTypeFilter::Required,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ServiceTypeFilter::All => i18n::t("type_all"),
            ServiceTypeFilter::Suggestion => i18n::t("type_suggestion"),
            ServiceTypeFilter::Critical => i18n::t("type_critical"),
            ServiceTypeFilter::Required => i18n::t("type_required"),
        }
    }

    pub fn next(self) -> Self {
        let index = Self::ALL
            .iter()
            .position(|filter| *filter == self)
            .unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    fn wanted(self) -> Option<ServiceType> {
        match self {
            ServiceTypeFilter::All => None,
            ServiceTypeFilter::Suggestion => Some(ServiceType::Suggestion),
            ServiceTypeFilter::Critical => Some(ServiceType::Critical),
            ServiceTypeFilter::Required => Some(ServiceType::Required),
        }
    }

    pub fn matches(self, service: &Service) -> bool {
        match self.wanted() {
            None => true,
            Some(service_type) => {
                service_db::lookup(&service.name).map(|entry| entry.service_type())
                    == Some(service_type)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceView {
    Services,
    Others,
    Devices,
}

impl ServiceView {
    pub const ALL: [ServiceView; 3] = [
        ServiceView::Services,
        ServiceView::Others,
        ServiceView::Devices,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ServiceView::Services => i18n::t("view_services"),
            ServiceView::Others => i18n::t("view_others"),
            ServiceView::Devices => i18n::t("view_devices"),
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.position() + 1) % Self::ALL.len()]
    }

    pub fn previous(self) -> Self {
        Self::ALL[(self.position() + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    fn position(self) -> usize {
        Self::ALL.iter().position(|view| *view == self).unwrap_or(0)
    }

    pub fn matches(self, service: &Service) -> bool {
        match self {
            ServiceView::Services => service.name.ends_with(".service"),
            ServiceView::Devices => service.name.ends_with(".device"),
            ServiceView::Others => {
                !service.name.ends_with(".service") && !service.name.ends_with(".device")
            }
        }
    }

    pub fn is_manageable(self) -> bool {
        self != ServiceView::Devices
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Name,
    BootTime,
}

impl SortBy {
    pub fn label(self) -> &'static str {
        match self {
            SortBy::Name => i18n::t("tui_sort_name"),
            SortBy::BootTime => i18n::t("tui_sort_time"),
        }
    }

    pub fn next(self) -> Self {
        match self {
            SortBy::Name => SortBy::BootTime,
            SortBy::BootTime => SortBy::Name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(name: &str, active: &str, enabled: &str) -> Service {
        Service {
            name: name.to_string(),
            active: active.to_string(),
            sub: "running".to_string(),
            description: String::new(),
            enabled: enabled.to_string(),
        }
    }

    #[test]
    fn status_filter_matches_expected_states() {
        let active = service("sshd.service", "active", "enabled");
        let disabled = service("cups.service", "inactive", "disabled");
        let masked_runtime = service("net.service", "inactive", "masked-runtime");
        assert!(StatusFilter::Active.matches(&active));
        assert!(!StatusFilter::Active.matches(&disabled));
        assert!(StatusFilter::Disabled.matches(&disabled));
        assert!(StatusFilter::Masked.matches(&masked_runtime));
        assert!(!StatusFilter::Masked.matches(&active));
    }

    #[test]
    fn service_type_filter_uses_the_knowledge_base() {
        let network_manager = service("NetworkManager.service", "active", "enabled");
        assert!(ServiceTypeFilter::Critical.matches(&network_manager));
        assert!(!ServiceTypeFilter::Suggestion.matches(&network_manager));
    }

    #[test]
    fn service_view_splits_units_by_type() {
        let service_unit = service("sshd.service", "active", "enabled");
        let device_unit = service("dev-sda1.device", "active", "plugged");
        let socket_unit = service("cups.socket", "active", "enabled");

        assert!(ServiceView::Services.matches(&service_unit));
        assert!(!ServiceView::Services.matches(&device_unit));
        assert!(ServiceView::Devices.matches(&device_unit));
        assert!(!ServiceView::Devices.matches(&socket_unit));
        assert!(ServiceView::Others.matches(&socket_unit));
        assert!(!ServiceView::Others.matches(&service_unit));
        assert!(!ServiceView::Others.matches(&device_unit));

        assert!(ServiceView::Services.is_manageable());
        assert!(!ServiceView::Devices.is_manageable());
    }

    #[test]
    fn service_view_cycles_back_to_the_first_variant() {
        let mut view = ServiceView::Services;
        for _ in 0..ServiceView::ALL.len() {
            view = view.next();
        }
        assert_eq!(view, ServiceView::Services);
    }

    #[test]
    fn filters_cycle_back_to_the_first_variant() {
        let mut status = StatusFilter::All;
        for _ in 0..StatusFilter::ALL.len() {
            status = status.next();
        }
        assert_eq!(status, StatusFilter::All);

        let mut service_type = ServiceTypeFilter::All;
        for _ in 0..ServiceTypeFilter::ALL.len() {
            service_type = service_type.next();
        }
        assert_eq!(service_type, ServiceTypeFilter::All);
    }
}
