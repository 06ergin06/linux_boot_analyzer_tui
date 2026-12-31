use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;

use crate::autostart::{self, AutostartEntry};
use crate::backups::{self, Backup};
use crate::config;
use crate::custom_profiles::{self, CustomProfile};
use crate::filters::{ServiceTypeFilter, ServiceView, SortBy, StatusFilter};
use crate::i18n;
use crate::privilege::{self, Action};
use crate::system::{self, Service, SystemData, parse_duration_seconds};
use crate::{profiles, service_db};

const MAX_DELAY: u32 = 600;
const DETAIL_SCROLL_PAGE: i32 = 5;
const PASSWORD_TTL: Duration = Duration::from_secs(300);
const CACHED_CREDENTIALS_TTL: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Analysis,
    Services,
    Autostart,
    Profiles,
    Backups,
}

impl Tab {
    pub const ALL: [Tab; 5] = [
        Tab::Analysis,
        Tab::Services,
        Tab::Autostart,
        Tab::Profiles,
        Tab::Backups,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Analysis => i18n::t("tab_analysis"),
            Tab::Services => i18n::t("tab_services"),
            Tab::Autostart => i18n::t("tab_autostart"),
            Tab::Profiles => i18n::t("tab_profiles"),
            Tab::Backups => i18n::t("tab_backups"),
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    Error,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UiLayout {
    pub tabs: Rect,
    pub list: Rect,
    pub second_list: Rect,
    pub detail: Rect,
    pub list_offset: u16,
    pub second_list_offset: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    None,
    Menu,
    Confirm,
    Password,
    Form,
    Delay,
    ProfileForm,
    Language,
}

pub struct OptimizableService {
    pub name: String,
    pub time: String,
    pub seconds: f64,
    pub suggestion: String,
}

pub struct InfoPane {
    pub title: String,
    pub lines: Vec<String>,
    pub scroll: u16,
}

enum Pending {
    Action(Action, String),
    Bulk {
        plan: profiles::Plan,
        states: BTreeMap<String, String>,
    },
    RemoveAutostart {
        name: String,
        path: PathBuf,
    },
    AddAutostart {
        name: String,
        command: String,
    },
    ApplyProfile {
        plan: profiles::Plan,
        states: BTreeMap<String, String>,
    },
    RestoreBackup(profiles::Plan),
    RemoveBackup {
        name: String,
        path: PathBuf,
    },
    RemoveCustomProfile {
        name: String,
        path: PathBuf,
    },
    CreateBackup(BTreeMap<String, String>),
    Journal(String),
}

impl Pending {
    fn needs_password(&self) -> bool {
        matches!(
            self,
            Pending::Action(..)
                | Pending::Bulk { .. }
                | Pending::ApplyProfile { .. }
                | Pending::RestoreBackup(..)
                | Pending::Journal(..)
        )
    }
}

enum CommandOutcome {
    Message(Result<String, String>),
    Info { title: String, lines: Vec<String> },
    JournalNeedsPassword(String),
}

pub struct LoaderMessage {
    pub generation: u64,
    pub data: Result<SystemData, String>,
}

pub struct App {
    pub tab: Tab,
    pub should_quit: bool,
    pub report_dir: Option<PathBuf>,
    pub loader_generation: u64,
    pub data: Option<SystemData>,
    pub selected: usize,
    pub autostart_selected: usize,
    pub view: ServiceView,
    pub profiles_selected: usize,
    pub profile_name: String,
    pub profile_form_index: usize,
    pub profile_form_rules: Vec<custom_profiles::RuleChoice>,
    pub backups_selected: usize,
    pub form_values: Vec<String>,
    pub form_index: usize,
    pub analysis_scroll: u16,
    pub analysis_max_scroll: Cell<u16>,
    pub info_max_scroll: Cell<u16>,
    pub service_detail_scroll: u16,
    pub profile_detail_scroll: u16,
    pub autostart_detail_scroll: u16,
    pub backup_detail_scroll: u16,
    pub service_detail_max_scroll: Cell<u16>,
    pub profile_detail_max_scroll: Cell<u16>,
    pub autostart_detail_max_scroll: Cell<u16>,
    pub backup_detail_max_scroll: Cell<u16>,
    pub loading: bool,
    pub status_filter: StatusFilter,
    pub service_type_filter: ServiceTypeFilter,
    pub sort: SortBy,
    pub query: String,
    pub searching: bool,
    pub reload_requested: bool,
    pub overlay: Overlay,
    pub menu_index: usize,
    pub language_index: usize,
    pub password_input: String,
    pub delay_input: String,
    pub delay_replace: bool,
    pub message: Option<String>,
    pub level: Level,
    pub running: bool,
    pub too_small: bool,
    pub layout: Cell<UiLayout>,
    pub info: Option<InfoPane>,
    clipboard: Option<String>,
    password: Option<String>,
    password_at: Option<Instant>,
    cached_credentials: fn() -> bool,
    cached_credentials_at: Option<Instant>,
    cached_credentials_ok: bool,
    pending: Option<Pending>,
    command_tx: Sender<CommandOutcome>,
    command_rx: Receiver<CommandOutcome>,
}

impl App {
    pub fn new() -> Self {
        let (command_tx, command_rx) = mpsc::channel();
        Self {
            tab: Tab::Analysis,
            should_quit: false,
            report_dir: None,
            loader_generation: 0,
            data: None,
            selected: 0,
            autostart_selected: 0,
            view: ServiceView::Services,
            profiles_selected: 0,
            profile_name: String::new(),
            profile_form_index: 0,
            profile_form_rules: vec![
                custom_profiles::RuleChoice::Skip;
                custom_profiles::CANDIDATES.len()
            ],
            backups_selected: 0,
            form_values: Vec::new(),
            form_index: 0,
            analysis_scroll: 0,
            analysis_max_scroll: Cell::new(0),
            info_max_scroll: Cell::new(0),
            service_detail_scroll: 0,
            profile_detail_scroll: 0,
            autostart_detail_scroll: 0,
            backup_detail_scroll: 0,
            service_detail_max_scroll: Cell::new(0),
            profile_detail_max_scroll: Cell::new(0),
            autostart_detail_max_scroll: Cell::new(0),
            backup_detail_max_scroll: Cell::new(0),
            loading: true,
            status_filter: StatusFilter::All,
            service_type_filter: ServiceTypeFilter::All,
            sort: SortBy::BootTime,
            query: String::new(),
            searching: false,
            reload_requested: false,
            overlay: Overlay::None,
            menu_index: 0,
            language_index: 0,
            password_input: String::new(),
            delay_input: String::new(),
            delay_replace: false,
            message: None,
            level: Level::Info,
            running: false,
            too_small: false,
            layout: Cell::new(UiLayout::default()),
            info: None,
            clipboard: None,
            password: None,
            password_at: None,
            cached_credentials: privilege::has_cached_credentials,
            cached_credentials_at: None,
            cached_credentials_ok: false,
            pending: None,
            command_tx,
            command_rx,
        }
    }

    pub fn next_load_generation(&mut self) -> u64 {
        self.loader_generation += 1;
        self.loader_generation
    }

    pub fn poll_data(&mut self, receiver: &Receiver<LoaderMessage>) {
        match receiver.try_recv() {
            Ok(message) => {
                if message.generation != self.loader_generation {
                    return;
                }
                let data = match message.data {
                    Ok(data) => data,
                    Err(error) => {
                        self.loading = false;
                        self.notify(error, Level::Error);
                        return;
                    }
                };
                let warning = data.services_warning.clone();
                let previous = self.selected_service().map(|service| service.name.clone());
                self.data = Some(data);
                self.loading = false;
                let count = self.visible_services().len();
                let fallback = self.selected.min(count.saturating_sub(1));
                self.selected = previous
                    .and_then(|name| {
                        self.visible_services()
                            .iter()
                            .position(|service| service.name == name)
                    })
                    .unwrap_or(fallback);
                self.analysis_scroll = 0;
                self.reset_detail_scrolls();

                if let Some(warning) = warning {
                    let text = i18n::fill(i18n::t("tui_enabled_warning"), &[&warning]);
                    self.notify(text, Level::Error);
                }

                let autostart_count = self.autostart_entries().len();
                self.autostart_selected = self
                    .autostart_selected
                    .min(autostart_count.saturating_sub(1));
                let profile_count = self.profile_count();
                self.profiles_selected =
                    self.profiles_selected.min(profile_count.saturating_sub(1));
                let backup_count = self.backups().len();
                self.backups_selected = self.backups_selected.min(backup_count.saturating_sub(1));
            }
            Err(TryRecvError::Disconnected) => self.loading = false,
            Err(TryRecvError::Empty) => {}
        }
    }

    fn notify(&mut self, text: String, level: Level) {
        self.message = Some(text);
        self.level = level;
    }

    fn clear_message(&mut self) {
        self.message = None;
        self.level = Level::Info;
    }

    // Two `systemctl` processes would race over the same unit states.
    fn refuse_while_running(&mut self) -> bool {
        if self.running {
            self.notify(i18n::t("tui_busy").to_string(), Level::Info);
            return true;
        }
        false
    }

    pub fn poll_command(&mut self) {
        match self.command_rx.try_recv() {
            Ok(CommandOutcome::Message(Ok(output))) => {
                self.running = false;
                self.notify(
                    if output.is_empty() {
                        i18n::t("tui_done").to_string()
                    } else {
                        output
                    },
                    Level::Success,
                );
                self.reload_requested = true;
            }
            Ok(CommandOutcome::Message(Err(error))) => {
                self.running = false;
                if privilege::is_auth_failure(&error) {
                    self.password = None;
                    self.password_at = None;
                    self.cached_credentials_at = None;
                    self.cached_credentials_ok = false;
                }
                self.notify(error, Level::Error);
                self.reload_requested = true;
            }
            Ok(CommandOutcome::Info { title, lines }) => {
                self.running = false;
                self.info = Some(InfoPane {
                    title,
                    lines,
                    scroll: 0,
                });
            }
            Ok(CommandOutcome::JournalNeedsPassword(unit)) => {
                self.running = false;
                self.info = None;
                self.pending = Some(Pending::Journal(unit));
                self.password_input.clear();
                self.run_pending();
            }
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
        }
    }

    pub fn visible_services(&self) -> Vec<&Service> {
        let Some(services) = self.services() else {
            return Vec::new();
        };

        let query = self.query.to_lowercase();
        let mut visible: Vec<&Service> = services
            .iter()
            .filter(|service| self.view.matches(service))
            .filter(|service| self.status_filter.matches(service))
            .filter(|service| self.service_type_filter.matches(service))
            .filter(|service| {
                query.is_empty()
                    || service.name.to_lowercase().contains(&query)
                    || service.description.to_lowercase().contains(&query)
            })
            .collect();

        match self.sort {
            SortBy::Name => visible.sort_by(|a, b| {
                a.name
                    .to_lowercase()
                    .cmp(&b.name.to_lowercase())
                    .then_with(|| a.name.cmp(&b.name))
            }),
            SortBy::BootTime => {
                let times: HashMap<&str, f64> = self
                    .blame_times()
                    .into_iter()
                    .map(|(name, time)| (name, parse_duration_seconds(time)))
                    .collect();
                visible.sort_by(|a, b| {
                    let a_time = times.get(a.name.as_str()).copied().unwrap_or(0.0);
                    let b_time = times.get(b.name.as_str()).copied().unwrap_or(0.0);
                    b_time.total_cmp(&a_time).then_with(|| a.name.cmp(&b.name))
                });
            }
        }

        visible
    }

    pub fn blame_times(&self) -> HashMap<&str, &str> {
        self.data
            .as_ref()
            .and_then(|data| data.blame.as_ref().ok())
            .map(|entries| {
                entries
                    .iter()
                    .map(|entry| (entry.name.as_str(), entry.time.as_str()))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn selected_service(&self) -> Option<&Service> {
        self.visible_services().get(self.selected).copied()
    }

    pub fn available_actions(&self) -> Vec<Action> {
        self.selected_service()
            .map(available_actions_for)
            .unwrap_or_default()
    }

    pub fn view_total(&self) -> usize {
        self.services().map_or(0, |services| {
            services
                .iter()
                .filter(|service| self.view.matches(service))
                .count()
        })
    }

    pub fn optimizable_services(&self) -> Vec<OptimizableService> {
        let Some(data) = &self.data else {
            return Vec::new();
        };
        let (Ok(blame), Ok(services)) = (&data.blame, &data.services) else {
            return Vec::new();
        };
        let safe = &profiles::data().safe_to_disable_services;

        let mut optimizable: Vec<OptimizableService> = blame
            .iter()
            .filter(|entry| entry.name.ends_with(".service"))
            .filter(|entry| safe.contains(&entry.name))
            .filter_map(|entry| {
                let service = services.iter().find(|service| service.name == entry.name)?;
                if service.enabled != "enabled" && service.enabled != "enabled-runtime" {
                    return None;
                }
                let suggestion = service_db::lookup(&entry.name).map_or_else(String::new, |db| {
                    let suggestion = db.suggestion_text();
                    if suggestion.is_empty() {
                        db.description().to_string()
                    } else {
                        suggestion.to_string()
                    }
                });
                Some(OptimizableService {
                    name: entry.name.clone(),
                    time: entry.time.clone(),
                    seconds: parse_duration_seconds(&entry.time),
                    suggestion,
                })
            })
            .collect();

        optimizable.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
        optimizable
    }

    pub fn analysis_lines(&self) -> Vec<String> {
        let Some(data) = &self.data else {
            return vec![if self.loading {
                i18n::t("tui_loading").to_string()
            } else {
                i18n::t("tui_no_data").to_string()
            }];
        };

        let mut lines = vec![
            i18n::t("tui_system").to_string(),
            labelled(i18n::t("sys_os"), &data.info.os),
            labelled(i18n::t("sys_kernel"), &data.info.kernel),
            labelled(i18n::t("sys_ram"), &data.info.ram),
            labelled(i18n::t("sys_uptime"), &data.info.uptime),
        ];
        if let Some(warning) = &data.services_warning {
            lines.push(format!(
                "  {}",
                i18n::fill(i18n::t("tui_enabled_warning"), &[warning])
            ));
        }
        lines.push(String::new());
        lines.push(i18n::t("boot_suresi").to_string());

        match &data.boot {
            Ok(boot) => {
                lines.push(format!("  {}: {}", i18n::t("toplam_boot"), boot.total));
                lines.push(format!("  {}", boot.detail));
                for stage in system::parse_breakdown(&boot.detail) {
                    // systemd prints these names in English. The table has a
                    // translation for each of them (comp_firmware, comp_kernel,
                    // ...) and returns an unknown label unchanged.
                    let key = format!("comp_{}", stage.label.to_lowercase());
                    let label = if i18n::has(&key) {
                        i18n::t(&key)
                    } else {
                        stage.label.as_str()
                    };
                    lines.push(format!("    {label}: {}", stage.time));
                }
            }
            Err(err) => lines.push(format!("  {err}")),
        }

        lines.push(String::new());
        lines.push(i18n::t("startup_optimizasyonu").to_string());
        let optimizable = match (&data.blame, &data.services) {
            (Err(err), _) | (_, Err(err)) => {
                lines.push(format!("  {err}"));
                None
            }
            _ => Some(self.optimizable_services()),
        };
        match optimizable {
            None => {}
            Some(optimizable) if optimizable.is_empty() => {
                if data.services_warning.is_none() {
                    lines.push(format!("  {}", i18n::t("no_optimizable_services")));
                }
            }
            Some(optimizable) => {
                let total: f64 = optimizable.iter().map(|item| item.seconds).sum();
                lines.push(format!(
                    "  {}: ~{total:.2} {}",
                    i18n::t("tui_potential_savings"),
                    i18n::t("tui_second")
                ));
                lines.push(format!("  {}", i18n::t("tui_suggested_services")));
                for item in &optimizable {
                    lines.push(format!("    {:>10}  {}", item.time, item.name));
                    if !item.suggestion.is_empty() {
                        lines.push(format!("      {}", item.suggestion));
                    }
                }
                lines.push(format!("  {}", i18n::t("tui_optimize_hint")));
            }
        }

        lines.push(String::new());
        lines.push(i18n::t("tui_slowest_services").to_string());
        match &data.blame {
            Ok(entries) => {
                for entry in entries
                    .iter()
                    .filter(|entry| entry.name.ends_with(".service"))
                    .take(20)
                {
                    lines.push(format!("  {:>10}  {}", entry.time, entry.name));
                }
            }
            Err(err) => lines.push(format!("  {err}")),
        }

        lines
    }

    pub fn confirmation_prompt(&self) -> String {
        match &self.pending {
            Some(Pending::Action(action, unit)) => {
                i18n::fill(i18n::t(action.prompt_key()), &[unit])
            }
            Some(Pending::Bulk { plan, .. }) => {
                i18n::fill(i18n::t("tui_prompt_bulk"), &[&plan.summary()])
            }
            Some(Pending::RemoveAutostart { name, path }) => {
                let trash = trash_dir_display();
                i18n::fill(
                    i18n::t("tui_remove_autostart"),
                    &[name, &trash, &path.display().to_string()],
                )
            }
            Some(Pending::ApplyProfile { plan, .. }) => {
                i18n::fill(i18n::t("tui_apply_profile_prompt"), &[&plan.summary()])
            }
            Some(Pending::RestoreBackup(plan)) => {
                i18n::fill(i18n::t("tui_restore_backup_prompt"), &[&plan.summary()])
            }
            Some(Pending::RemoveBackup { name, path }) => {
                let trash = trash_dir_display();
                i18n::fill(
                    i18n::t("tui_delete_backup_prompt"),
                    &[name, &trash, &path.display().to_string()],
                )
            }
            Some(Pending::RemoveCustomProfile { name, path }) => {
                let trash = trash_dir_display();
                i18n::fill(
                    i18n::t("tui_delete_profile_prompt"),
                    &[name, &trash, &path.display().to_string()],
                )
            }
            Some(Pending::AddAutostart { .. })
            | Some(Pending::CreateBackup(..))
            | Some(Pending::Journal(_))
            | None => i18n::t("tui_prompt_confirm").to_string(),
        }
    }

    pub fn backups(&self) -> &[Backup] {
        self.data
            .as_ref()
            .and_then(|data| data.backups.as_ref().ok())
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn backups_error(&self) -> Option<&str> {
        self.data
            .as_ref()
            .and_then(|data| data.backups.as_ref().err())
            .map(String::as_str)
    }

    pub fn autostart_error(&self) -> Option<&str> {
        self.data
            .as_ref()
            .and_then(|data| data.autostart.as_ref().err())
            .map(String::as_str)
    }

    pub fn custom_profiles_error(&self) -> Option<&str> {
        self.data
            .as_ref()
            .and_then(|data| data.custom_profiles.as_ref().err())
            .map(String::as_str)
    }

    pub fn selected_profile(&self) -> Option<&'static str> {
        profiles::ids().get(self.profiles_selected).copied()
    }

    pub fn custom_profiles(&self) -> &[CustomProfile] {
        self.data
            .as_ref()
            .and_then(|data| data.custom_profiles.as_ref().ok())
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn selected_custom_profile(&self) -> Option<&CustomProfile> {
        let builtin = profiles::ids().len();
        self.custom_profiles()
            .get(self.profiles_selected.checked_sub(builtin)?)
    }

    pub fn profile_count(&self) -> usize {
        profiles::ids().len() + self.custom_profiles().len()
    }

    pub fn selected_backup(&self) -> Option<&Backup> {
        self.backups().get(self.backups_selected)
    }

    pub fn profile_savings(&self, profile_id: &str) -> f64 {
        let Some(profile) = profiles::data().profiles.get(profile_id) else {
            return 0.0;
        };
        self.savings_of(profile.services.iter())
    }

    pub fn custom_profile_savings(&self, profile: &CustomProfile) -> f64 {
        self.savings_of(profile.services.iter())
    }

    fn savings_of<'a>(&self, rules: impl Iterator<Item = (&'a String, &'a String)>) -> f64 {
        let states = self.current_states();
        let times = self.blame_times();

        rules
            .filter(|(_, action)| action.as_str() == "disable")
            .filter_map(|(name, _)| {
                let (enabled, _, _) = states.get(name.as_str()).copied()?;
                if !profiles::is_enabled(enabled) {
                    return None;
                }
                times
                    .get(name.as_str())
                    .map(|time| parse_duration_seconds(time))
            })
            .sum()
    }

    pub fn take_clipboard(&mut self) -> Option<String> {
        self.clipboard.take()
    }

    fn current_states(&self) -> HashMap<&str, (&str, &str, &str)> {
        self.services()
            .map(|services| {
                services
                    .iter()
                    .map(|service| {
                        (
                            service.name.as_str(),
                            (
                                service.enabled.as_str(),
                                service.active.as_str(),
                                service.sub.as_str(),
                            ),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn build_plan(&self, enable: &[String], disable: &[String]) -> profiles::Plan {
        let current = self.current_states();
        let mut plan = profiles::Plan::default();

        for name in enable {
            let Some((enabled, active, sub)) = current.get(name.as_str()).copied() else {
                continue;
            };
            let locked = is_locked_enabled_state(enabled);
            let masked = is_masked_state(enabled, sub);
            if !locked && !profiles::is_enabled(enabled) {
                plan.enable.push(name.clone());
            }
            if !masked && active != "active" {
                plan.start.push(name.clone());
            }
        }

        for name in disable {
            let Some((enabled, active, sub)) = current.get(name.as_str()).copied() else {
                continue;
            };
            let locked = is_locked_enabled_state(enabled);
            let masked = is_masked_state(enabled, sub);
            if !locked && profiles::is_enabled(enabled) {
                plan.disable.push(name.clone());
            }
            if !masked && active == "active" {
                plan.stop.push(name.clone());
            }
        }

        plan
    }

    pub fn autostart_entries(&self) -> &[AutostartEntry] {
        self.data
            .as_ref()
            .and_then(|data| data.autostart.as_ref().ok())
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn selected_autostart(&self) -> Option<&AutostartEntry> {
        self.autostart_entries().get(self.autostart_selected)
    }

    pub fn report(&self) -> String {
        let mut report = format!(
            "{}\n{}\n\n",
            i18n::t("tui_report_title"),
            "=".repeat(i18n::t("tui_report_title").chars().count())
        );
        for line in self.analysis_lines() {
            report.push_str(&line);
            report.push('\n');
        }
        report.push_str(&format!("\n{}\n", i18n::t("tui_report_footer")));
        report
    }

    fn export_report(&mut self) {
        if self.tab != Tab::Analysis {
            return;
        }
        let dir = match &self.report_dir {
            Some(dir) => dir.clone(),
            None => match config::reports_dir() {
                Some(dir) => dir,
                None => {
                    self.clipboard = Some(self.report());
                    self.notify(i18n::t("tui_report_no_dir").to_string(), Level::Error);
                    return;
                }
            },
        };
        if let Err(err) = std::fs::create_dir_all(&dir) {
            self.clipboard = Some(self.report());
            let text = i18n::fill(
                i18n::t("tui_report_failed"),
                &[&dir.display().to_string(), &err.to_string()],
            );
            self.notify(text, Level::Error);
            return;
        }
        let path = report_path_in(&dir);
        self.write_report(&path);
    }

    fn write_report(&mut self, path: &str) {
        let report = self.report();
        let written = crate::file::write_atomic(std::path::Path::new(path), report.as_bytes());
        self.clipboard = Some(report);
        match written {
            Ok(()) => {
                let text = i18n::fill(i18n::t("tui_report_copied"), &[path]);
                self.notify(text, Level::Success);
            }
            Err(err) => {
                let text = i18n::fill(i18n::t("tui_report_failed"), &[path, &err.to_string()]);
                self.notify(text, Level::Error);
            }
        }
    }

    fn services(&self) -> Option<&[Service]> {
        self.data
            .as_ref()?
            .services
            .as_ref()
            .ok()
            .map(Vec::as_slice)
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        // Some platforms report key release as well; only act on presses.
        if key.kind != KeyEventKind::Press {
            return;
        }

        // Raw mode hands Ctrl-C over as a key instead of a signal, so it has to
        // be answered here; it quits from any screen, overlay included.
        if ctrl_c(key) {
            self.should_quit = true;
            return;
        }

        // While the terminal is too small only the notice is drawn: only q is
        // answered (Ctrl-C already quits above), and it must not reach an
        // invisible overlay, search box or info pane.
        if self.too_small {
            if key.code == KeyCode::Char('q') {
                self.should_quit = true;
            }
            return;
        }

        match self.overlay {
            Overlay::Password => return self.handle_password_key(key),
            Overlay::Menu => return self.handle_menu_key(key),
            Overlay::Confirm => return self.handle_confirm_key(key),
            Overlay::Form => return self.handle_form_key(key),
            Overlay::Delay => return self.handle_delay_key(key),
            Overlay::ProfileForm => return self.handle_profile_form_key(key),
            Overlay::Language => return self.handle_language_key(key),
            Overlay::None => {}
        }

        if self.info.is_some() {
            return self.handle_info_key(key);
        }

        if self.searching {
            match key.code {
                KeyCode::Enter => self.searching = false,
                KeyCode::Esc => {
                    self.searching = false;
                    self.query.clear();
                    self.reset_selection();
                }
                KeyCode::Up => self.move_up(),
                KeyCode::Down => self.move_down(),
                KeyCode::Backspace => {
                    self.query.pop();
                    self.reset_selection();
                }
                KeyCode::Char(character) => {
                    self.query.push(character);
                    self.reset_selection();
                }
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Tab => self.select_next_tab(),
            KeyCode::BackTab => self.select_previous_tab(),
            KeyCode::Char(digit @ '1'..='5') => self.select_tab(digit),
            KeyCode::Right => self.cycle_view(),
            KeyCode::Left => self.cycle_view_back(),
            KeyCode::Down | KeyCode::Char('j') => self.move_down(),
            KeyCode::Up | KeyCode::Char('k') => self.move_up(),
            KeyCode::Char('J') => self.scroll_detail(1),
            KeyCode::Char('K') => self.scroll_detail(-1),
            KeyCode::PageDown => self.page_down(),
            KeyCode::PageUp => self.page_up(),
            KeyCode::Enter | KeyCode::Char('a') => self.primary_action(),
            KeyCode::Char('/') if self.tab == Tab::Services => {
                self.query.clear();
                self.searching = true;
                self.reset_selection();
            }
            KeyCode::Char('f') if self.tab == Tab::Services => {
                self.status_filter = self.status_filter.next();
                self.reset_selection();
            }
            KeyCode::Char('t') if self.tab == Tab::Services => {
                self.service_type_filter = self.service_type_filter.next();
                self.reset_selection();
            }
            KeyCode::Char('s') if self.tab == Tab::Services => {
                self.sort = self.sort.next();
                self.reset_selection();
            }
            KeyCode::Char('o') => self.begin_quick_optimize(),
            KeyCode::Char('w') => self.export_report(),
            KeyCode::Char('?') => self.open_help(),
            KeyCode::Char('L') => self.open_language_menu(),
            KeyCode::Char('b') => self.begin_create_backup(),
            KeyCode::Char('v') => self.cycle_view(),
            KeyCode::Char(' ') => self.toggle_autostart(),
            KeyCode::Char('n') => self.begin_add_form(),
            KeyCode::Char('x') => self.remove_selected(),
            KeyCode::Char('r') if !self.loading => {
                if !self.refuse_while_running() {
                    self.loading = true;
                    self.reload_requested = true;
                }
            }
            KeyCode::Char('l') => self.show_journal(),
            KeyCode::Char('d') => self.secondary_action(),
            KeyCode::Char('D') => self.show_dependencies(true),
            _ => {}
        }
    }

    fn handle_info_key(&mut self, key: KeyEvent) {
        if self.info.is_none() {
            return;
        }
        let max_scroll = self.info_max_scroll.get();

        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.info = None,
            KeyCode::Down | KeyCode::Char('j') => self.scroll_info(1),
            KeyCode::Up | KeyCode::Char('k') => self.scroll_info(-1),
            KeyCode::PageDown => self.scroll_info(10),
            KeyCode::PageUp => self.scroll_info(-10),
            KeyCode::Home | KeyCode::Char('g') => {
                if let Some(info) = self.info.as_mut() {
                    info.scroll = 0;
                }
            }
            KeyCode::End | KeyCode::Char('G') => {
                if let Some(info) = self.info.as_mut() {
                    info.scroll = max_scroll;
                }
            }
            _ => {}
        }
    }

    fn scroll_info(&mut self, delta: i32) {
        let max = self.info_max_scroll.get();
        let Some(info) = self.info.as_mut() else {
            return;
        };
        scroll_by(&mut info.scroll, max, delta);
    }

    pub fn handle_mouse(&mut self, mouse: MouseEvent) {
        if self.too_small {
            return;
        }
        let layout = self.layout.get();
        match mouse.kind {
            MouseEventKind::ScrollDown => {
                self.handle_mouse_scroll(1, mouse.column, mouse.row, layout)
            }
            MouseEventKind::ScrollUp => {
                self.handle_mouse_scroll(-1, mouse.column, mouse.row, layout)
            }
            MouseEventKind::Down(MouseButton::Left)
                if self.overlay == Overlay::None && self.info.is_none() =>
            {
                self.handle_mouse_click(mouse.column, mouse.row, layout);
            }

            _ => {}
        }
    }

    fn handle_mouse_scroll(&mut self, delta: i32, column: u16, row: u16, layout: UiLayout) {
        if self.info.is_some() {
            self.scroll_info(delta * 3);
            return;
        }
        if self.overlay != Overlay::None {
            return;
        }
        if self.tab == Tab::Analysis {
            self.scroll_analysis(delta * 3);
            return;
        }
        if rect_contains(layout.detail, column, row) {
            self.scroll_detail(delta * 3);
            return;
        }
        if rect_contains(layout.list, column, row) || rect_contains(layout.second_list, column, row)
        {
            if delta > 0 {
                self.move_down();
            } else {
                self.move_up();
            }
        }
    }

    fn handle_mouse_click(&mut self, column: u16, row: u16, layout: UiLayout) {
        if rect_contains(layout.tabs, column, row) {
            if let Some(tab) = tab_at_column(column, layout.tabs) {
                self.tab = tab;
                self.searching = false;
                self.reset_detail_scrolls();
            }
            return;
        }

        match self.tab {
            Tab::Services => {
                if let Some(index) = row_index(layout.list, layout.list_offset, column, row)
                    && index < self.visible_services().len()
                {
                    self.selected = index;
                    self.service_detail_scroll = 0;
                }
            }
            Tab::Autostart => {
                if let Some(index) = row_index(layout.list, layout.list_offset, column, row)
                    && index < self.autostart_entries().len()
                {
                    self.autostart_selected = index;
                    self.autostart_detail_scroll = 0;
                }
            }
            Tab::Profiles => {
                if let Some(index) = row_index(layout.list, layout.list_offset, column, row)
                    && index < profiles::ids().len()
                {
                    self.profiles_selected = index;
                    self.profile_detail_scroll = 0;
                } else if let Some(index) =
                    row_index(layout.second_list, layout.second_list_offset, column, row)
                {
                    let index = profiles::ids().len() + index;
                    if index < self.profile_count() {
                        self.profiles_selected = index;
                        self.profile_detail_scroll = 0;
                    }
                }
            }
            Tab::Backups => {
                if let Some(index) = row_index(layout.list, layout.list_offset, column, row)
                    && index < self.backups().len()
                {
                    self.backups_selected = index;
                    self.backup_detail_scroll = 0;
                }
            }
            Tab::Analysis => {}
        }
    }

    fn show_journal(&mut self) {
        if self.tab != Tab::Services {
            return;
        }
        if !self.view.is_manageable() {
            self.notify(
                i18n::t("tui_device_not_manageable").to_string(),
                Level::Info,
            );
            return;
        }
        let Some(unit) = self.selected_service().map(|service| service.name.clone()) else {
            return;
        };

        self.expire_password();
        let password = self.password.clone();
        let sender = self.command_tx.clone();
        if self.refuse_while_running() {
            return;
        }
        self.running = true;
        self.clear_message();
        spawn_command_worker(sender, move || match system::journal(&unit, 200) {
            Ok(text) => journal_outcome(&unit, Ok(text)),
            Err(system::JournalError::PermissionDenied(_)) => match password {
                Some(password) => {
                    journal_outcome(&unit, system::journal_privileged(&unit, 200, &password))
                }
                None => CommandOutcome::JournalNeedsPassword(unit),
            },
            Err(error) => journal_outcome(&unit, Err(error.message().to_string())),
        });
    }

    fn show_dependencies(&mut self, reverse: bool) {
        if self.tab != Tab::Services {
            return;
        }
        if !self.view.is_manageable() {
            self.notify(
                i18n::t("tui_device_not_manageable").to_string(),
                Level::Info,
            );
            return;
        }
        let Some(unit) = self.selected_service().map(|service| service.name.clone()) else {
            return;
        };

        let sender = self.command_tx.clone();
        if self.refuse_while_running() {
            return;
        }
        self.running = true;
        self.clear_message();
        spawn_command_worker(sender, move || {
            let text = system::dependencies(&unit, reverse).unwrap_or_else(|err| err);
            let key = if reverse {
                "tui_title_reverse_dependencies"
            } else {
                "tui_title_dependencies"
            };
            let title = i18n::fill(i18n::t(key), &[&unit]);
            CommandOutcome::Info {
                title,
                lines: text.lines().map(str::to_string).collect(),
            }
        });
    }

    fn handle_menu_key(&mut self, key: KeyEvent) {
        let actions = self.available_actions();
        match key.code {
            KeyCode::Esc => self.overlay = Overlay::None,
            KeyCode::Down | KeyCode::Char('j') => {
                if !actions.is_empty() {
                    self.menu_index = (self.menu_index + 1).min(actions.len() - 1);
                }
            }
            KeyCode::Up | KeyCode::Char('k') => self.menu_index = self.menu_index.saturating_sub(1),
            KeyCode::Enter => {
                if let Some(action) = actions.get(self.menu_index).copied() {
                    self.choose_action(action);
                }
            }
            _ => {}
        }
    }

    fn handle_confirm_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('y') | KeyCode::Enter => self.run_pending(),
            KeyCode::Char('n') | KeyCode::Esc => {
                self.overlay = Overlay::None;
                self.pending = None;
            }
            _ => {}
        }
    }

    fn handle_password_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => {
                self.password = Some(std::mem::take(&mut self.password_input));
                self.password_at = Some(Instant::now());
                self.run_pending();
            }
            KeyCode::Esc => {
                self.overlay = Overlay::None;
                self.pending = None;
                self.password_input.clear();
            }
            KeyCode::Backspace => {
                self.password_input.pop();
            }
            KeyCode::Char(character) => self.password_input.push(character),
            _ => {}
        }
    }

    fn open_action_menu(&mut self) {
        if self.tab != Tab::Services || self.selected_service().is_none() {
            return;
        }
        // The original application disables the buttons for device units.
        if !self.view.is_manageable() {
            self.notify(
                i18n::t("tui_device_not_manageable").to_string(),
                Level::Info,
            );
            return;
        }
        self.menu_index = 0;
        self.overlay = Overlay::Menu;
    }

    fn choose_action(&mut self, action: Action) {
        if !self.available_actions().contains(&action) {
            return;
        }
        let Some(unit) = self.selected_service().map(|service| service.name.clone()) else {
            return;
        };
        self.pending = Some(Pending::Action(action, unit));
        self.overlay = Overlay::Confirm;
    }

    fn begin_quick_optimize(&mut self) {
        if self.tab != Tab::Analysis {
            return;
        }
        let problem = match &self.data {
            None => Some(i18n::t("tui_no_data").to_string()),
            Some(data) => {
                if let Err(err) = &data.blame {
                    Some(err.clone())
                } else if let Err(err) = &data.services {
                    Some(err.clone())
                } else {
                    data.services_warning
                        .as_ref()
                        .map(|warning| i18n::fill(i18n::t("tui_enabled_warning"), &[warning]))
                }
            }
        };
        if let Some(problem) = problem {
            self.notify(problem, Level::Error);
            return;
        }
        let units: Vec<String> = self
            .optimizable_services()
            .iter()
            .map(|item| item.name.clone())
            .collect();
        if units.is_empty() {
            self.notify(i18n::t("tui_nothing_to_optimize").to_string(), Level::Info);
            return;
        }
        let plan = self.build_plan(&[], &units);
        let states = self.backup_states();
        self.pending = Some(Pending::Bulk { plan, states });
        self.overlay = Overlay::Confirm;
    }

    pub fn expire_password(&mut self) {
        if self
            .password_at
            .is_some_and(|at| at.elapsed() >= PASSWORD_TTL)
        {
            self.password = None;
            self.password_at = None;
        }
    }

    fn has_cached_credentials(&mut self) -> bool {
        if let Some(at) = self.cached_credentials_at
            && at.elapsed() < CACHED_CREDENTIALS_TTL
        {
            return self.cached_credentials_ok;
        }
        let available = (self.cached_credentials)();
        self.cached_credentials_at = Some(Instant::now());
        self.cached_credentials_ok = available;
        available
    }

    fn should_ask_for_password(&mut self, needs_password: bool) -> bool {
        needs_password && self.password.is_none() && !self.has_cached_credentials()
    }

    fn run_pending(&mut self) {
        self.expire_password();
        let Some(pending) = self.pending.as_ref() else {
            return;
        };
        let needs_password = pending.needs_password();

        if self.refuse_while_running() {
            return;
        }

        if self.should_ask_for_password(needs_password) {
            self.info = None;
            self.password_input.clear();
            self.overlay = Overlay::Password;
            return;
        }

        self.overlay = Overlay::None;
        let Some(pending) = self.pending.take() else {
            return;
        };
        let password = self.password.clone().unwrap_or_default();
        let sender = self.command_tx.clone();
        self.running = true;
        self.clear_message();
        spawn_command_worker(sender, move || execute_pending(pending, &password));
    }

    fn perform(&mut self, pending: Pending) {
        self.pending = Some(pending);
        self.run_pending();
    }

    fn toggle_autostart(&mut self) {
        if self.tab != Tab::Autostart {
            return;
        }
        let Some(entry) = self.selected_autostart() else {
            return;
        };
        let result = autostart::toggle(entry);
        self.finish_local(result);
    }

    fn begin_delay_edit(&mut self) {
        if self.tab != Tab::Autostart {
            return;
        }
        let Some(delay) = self.selected_autostart().map(|entry| entry.delay) else {
            return;
        };
        self.delay_input = delay.to_string();
        self.delay_replace = true;
        self.overlay = Overlay::Delay;
    }

    fn handle_delay_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => self.save_autostart_delay(),
            KeyCode::Esc => self.overlay = Overlay::None,
            KeyCode::Up => self.step_delay(1),
            KeyCode::Down => self.step_delay(-1),
            KeyCode::Backspace => {
                self.delay_replace = false;
                self.delay_input.pop();
            }
            KeyCode::Char(digit) if digit.is_ascii_digit() && self.delay_input.len() < 4 => {
                if self.delay_replace {
                    self.delay_input.clear();
                    self.delay_replace = false;
                }
                let mut candidate = self.delay_input.clone();
                candidate.push(digit);
                if candidate
                    .parse::<u32>()
                    .is_ok_and(|value| value <= MAX_DELAY)
                {
                    self.delay_input = candidate;
                }
            }
            _ => {}
        }
    }

    fn step_delay(&mut self, delta: i32) {
        let current = self.delay_input.trim().parse::<u32>().unwrap_or(0);
        let next = (current as i32 + delta).clamp(0, MAX_DELAY as i32) as u32;
        self.delay_input = next.to_string();
        self.delay_replace = false;
    }

    fn save_autostart_delay(&mut self) {
        let Some(entry) = self.selected_autostart() else {
            self.overlay = Overlay::None;
            return;
        };
        let Some(delay) = parse_delay(&self.delay_input) else {
            self.notify(i18n::t("tui_delay_invalid").to_string(), Level::Error);
            return;
        };
        let result = autostart::set_delay(entry, delay);
        self.overlay = Overlay::None;
        self.finish_local(result);
    }

    fn begin_add_form(&mut self) {
        match self.tab {
            Tab::Autostart => {
                self.form_values = vec![String::new(), String::new()];
                self.form_index = 0;
                self.overlay = Overlay::Form;
            }
            Tab::Profiles => self.begin_new_custom_profile(),
            _ => {}
        }
    }

    fn begin_remove_autostart(&mut self) {
        if self.tab != Tab::Autostart {
            return;
        }
        let Some(entry) = self.selected_autostart() else {
            return;
        };
        self.pending = Some(Pending::RemoveAutostart {
            name: entry.name.clone(),
            path: entry.path.clone(),
        });
        self.overlay = Overlay::Confirm;
    }

    fn handle_form_key(&mut self, key: KeyEvent) {
        let fields = self.form_values.len();
        match key.code {
            KeyCode::Esc => self.overlay = Overlay::None,
            KeyCode::Enter => self.submit_form(),
            KeyCode::Tab | KeyCode::Down => self.form_index = (self.form_index + 1) % fields,
            KeyCode::BackTab | KeyCode::Up => {
                self.form_index = (self.form_index + fields - 1) % fields
            }
            KeyCode::Backspace => {
                if let Some(field) = self.form_values.get_mut(self.form_index) {
                    field.pop();
                }
            }
            KeyCode::Char(character) => {
                if let Some(field) = self.form_values.get_mut(self.form_index) {
                    field.push(character);
                }
            }
            _ => {}
        }
    }

    fn submit_form(&mut self) {
        let name = self.form_values.first().cloned().unwrap_or_default();
        let command = self.form_values.get(1).cloned().unwrap_or_default();

        if name.trim().is_empty() {
            self.notify(i18n::t("tui_name_required").to_string(), Level::Error);
            return;
        }
        if command.trim().is_empty() {
            self.notify(i18n::t("tui_command_required").to_string(), Level::Error);
            return;
        }

        self.overlay = Overlay::None;
        self.perform(Pending::AddAutostart { name, command });
    }

    fn finish_local(&mut self, result: Result<(), String>) {
        match result {
            Ok(()) => {
                self.notify(i18n::t("tui_autostart_updated").to_string(), Level::Success);
                self.reload_requested = true;
            }
            Err(error) => self.notify(error, Level::Error),
        }
    }

    fn primary_action(&mut self) {
        match self.tab {
            Tab::Services => self.open_action_menu(),
            Tab::Profiles => self.begin_apply_profile(),
            Tab::Backups => self.begin_restore_backup(),
            _ => {}
        }
    }

    fn secondary_action(&mut self) {
        match self.tab {
            Tab::Services => self.show_dependencies(false),
            Tab::Backups => self.begin_restore_backup(),
            Tab::Autostart => self.begin_delay_edit(),
            _ => {}
        }
    }

    fn remove_selected(&mut self) {
        match self.tab {
            Tab::Autostart => self.begin_remove_autostart(),
            Tab::Backups => self.begin_remove_backup(),
            Tab::Profiles => self.begin_remove_custom_profile(),
            _ => {}
        }
    }

    fn cycle_view(&mut self) {
        if self.tab == Tab::Services {
            self.view = self.view.next();
            self.reset_selection();
        }
    }

    fn cycle_view_back(&mut self) {
        if self.tab == Tab::Services {
            self.view = self.view.previous();
            self.reset_selection();
        }
    }

    fn backup_states(&self) -> BTreeMap<String, String> {
        self.services()
            .map(|services| {
                services
                    .iter()
                    .map(|service| (service.name.clone(), service.enabled.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn services_ready(&mut self) -> bool {
        if self.services().is_some() {
            true
        } else {
            self.notify(i18n::t("tui_no_data").to_string(), Level::Error);
            false
        }
    }

    fn begin_create_backup(&mut self) {
        if self.tab != Tab::Profiles && self.tab != Tab::Backups {
            return;
        }
        if !self.services_ready() {
            return;
        }
        let states = self.backup_states();
        self.perform(Pending::CreateBackup(states));
    }

    fn begin_apply_profile(&mut self) {
        if self.tab != Tab::Profiles {
            return;
        }
        if !self.services_ready() {
            return;
        }
        let (enable, disable) = match self.selected_custom_profile() {
            Some(profile) => profile.selections(),
            None => match self.selected_profile() {
                Some(profile_id) => profiles::selections(profile_id),
                None => return,
            },
        };

        let plan = self.build_plan(&enable, &disable);
        if plan.is_empty() {
            self.notify(i18n::t("tui_profile_matches").to_string(), Level::Info);
            return;
        }
        let states = self.backup_states();
        self.pending = Some(Pending::ApplyProfile { plan, states });
        self.overlay = Overlay::Confirm;
    }

    fn begin_new_custom_profile(&mut self) {
        self.profile_name.clear();
        self.profile_form_index = 0;
        self.profile_form_rules =
            vec![custom_profiles::RuleChoice::Skip; custom_profiles::CANDIDATES.len()];
        self.overlay = Overlay::ProfileForm;
    }

    fn handle_profile_form_key(&mut self, key: KeyEvent) {
        let rows = custom_profiles::CANDIDATES.len() + 1;
        match key.code {
            KeyCode::Esc => self.overlay = Overlay::None,
            KeyCode::Enter => self.submit_profile_form(),
            KeyCode::Tab | KeyCode::Down => {
                self.profile_form_index = (self.profile_form_index + 1) % rows
            }
            KeyCode::BackTab | KeyCode::Up => {
                self.profile_form_index = (self.profile_form_index + rows - 1) % rows
            }
            KeyCode::Char(' ') if self.profile_form_index > 0 => {
                if let Some(rule) = self.profile_form_rules.get_mut(self.profile_form_index - 1) {
                    *rule = rule.next();
                }
            }
            KeyCode::Backspace if self.profile_form_index == 0 => {
                self.profile_name.pop();
            }
            KeyCode::Char(character) if self.profile_form_index == 0 => {
                self.profile_name.push(character);
            }
            _ => {}
        }
    }

    fn submit_profile_form(&mut self) {
        let name = self.profile_name.trim().to_string();
        if name.is_empty() {
            self.notify(
                i18n::t("profile_name_girin_error").to_string(),
                Level::Error,
            );
            return;
        }

        let services = custom_profiles::form_rules(&self.profile_form_rules);
        if services.is_empty() {
            self.notify(i18n::t("profile_rules_required").to_string(), Level::Error);
            return;
        }

        self.overlay = Overlay::None;
        match custom_profiles::save(&name, &services) {
            Ok(_) => {
                self.notify(
                    i18n::fill(i18n::t("custom_profile_olusturuldu"), &[&name]),
                    Level::Success,
                );
                self.reload_requested = true;
            }
            Err(error) => self.notify(error, Level::Error),
        }
    }

    fn begin_remove_custom_profile(&mut self) {
        let Some(profile) = self.selected_custom_profile() else {
            return;
        };

        self.pending = Some(Pending::RemoveCustomProfile {
            name: profile.name.clone(),
            path: profile.path.clone(),
        });
        self.overlay = Overlay::Confirm;
    }

    fn begin_restore_backup(&mut self) {
        if self.tab != Tab::Backups {
            return;
        }
        if !self.services_ready() {
            return;
        }
        let Some(backup) = self.selected_backup() else {
            return;
        };

        let current = self.current_states();
        let mut plan = profiles::Plan::default();
        for (name, state) in &backup.services {
            let Some((enabled, active, sub)) = current.get(name.as_str()).copied() else {
                continue;
            };
            let current_masked = is_masked_state(enabled, sub);
            let target_masked = matches!(state.as_str(), "masked" | "masked-runtime");
            let target_enabled = profiles::is_enabled(state);
            let target_disabled = profiles::is_disabled(state);

            if target_masked {
                if !current_masked {
                    if profiles::is_enabled(enabled) {
                        plan.disable.push(name.clone());
                    }
                    plan.mask.push(name.clone());
                }
                if active == "active" {
                    plan.stop.push(name.clone());
                }
                continue;
            }

            // Unknown target states (for example a backup taken while the
            // enabled states were unreadable) must not change the system.
            if !target_enabled && !target_disabled {
                continue;
            }

            if current_masked {
                plan.unmask.push(name.clone());
            }

            if target_enabled {
                let needs_enable = current_masked
                    || enabled == "disabled"
                    || (enabled == "enabled-runtime" && state == "enabled");
                if needs_enable {
                    plan.enable.push(name.clone());
                    if active != "active" {
                        plan.start.push(name.clone());
                    }
                }
            } else {
                if current_masked || profiles::is_enabled(enabled) {
                    plan.disable.push(name.clone());
                }
                if active == "active" {
                    plan.stop.push(name.clone());
                }
            }
        }

        if plan.is_empty() {
            self.notify(i18n::t("tui_backup_matches").to_string(), Level::Info);
            return;
        }

        self.pending = Some(Pending::RestoreBackup(plan));
        self.overlay = Overlay::Confirm;
    }

    fn begin_remove_backup(&mut self) {
        if self.tab != Tab::Backups {
            return;
        }
        let Some(backup) = self.selected_backup() else {
            return;
        };

        self.pending = Some(Pending::RemoveBackup {
            name: backup.name.clone(),
            path: backup.path.clone(),
        });
        self.overlay = Overlay::Confirm;
    }

    fn open_help(&mut self) {
        let keys = [
            "tui_help_navigation",
            "tui_help_quit",
            "tui_help_tab",
            "tui_help_tab_keys",
            "tui_help_move",
            "tui_help_page",
            "tui_help_language",
            "tui_help_info",
            "tui_help_mouse",
            "",
            "tui_help_services",
            "tui_help_view",
            "tui_help_search",
            "tui_help_filters",
            "tui_help_actions",
            "tui_help_log",
            "tui_help_deps",
            "tui_help_detail_scroll",
            "",
            "tui_help_analysis",
            "tui_help_optimize",
            "tui_help_report",
            "",
            "tui_help_autostart",
            "tui_help_toggle",
            "tui_help_delay",
            "tui_help_add_remove",
            "",
            "tui_help_profiles",
            "tui_help_apply",
            "tui_help_custom_new",
            "tui_help_custom_delete",
            "tui_help_profile_backup",
            "tui_help_backups",
            "tui_help_backup",
            "tui_help_restore",
            "",
            "tui_help_reload",
        ];
        let mut lines: Vec<String> = keys.iter().map(|key| i18n::t(key).to_string()).collect();
        lines.push(String::new());
        lines.push(i18n::fill(
            i18n::t("tui_language_set"),
            &[i18n::lang().native_name()],
        ));

        self.info = Some(InfoPane {
            title: i18n::t("tui_help_title").to_string(),
            lines,
            scroll: 0,
        });
    }

    fn reset_selection(&mut self) {
        self.selected = 0;
        self.service_detail_scroll = 0;
    }

    fn open_language_menu(&mut self) {
        self.language_index = i18n::Lang::ALL
            .iter()
            .position(|lang| *lang == i18n::lang())
            .unwrap_or(0);
        self.overlay = Overlay::Language;
    }

    fn handle_language_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.overlay = Overlay::None,
            KeyCode::Down | KeyCode::Char('j') => {
                self.language_index = (self.language_index + 1).min(i18n::Lang::ALL.len() - 1);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.language_index = self.language_index.saturating_sub(1);
            }
            KeyCode::Enter => {
                if let Some(lang) = i18n::Lang::ALL.get(self.language_index).copied() {
                    i18n::choose(lang);
                    self.reset_detail_scrolls();
                }
                self.overlay = Overlay::None;
            }
            _ => {}
        }
    }

    fn select_next_tab(&mut self) {
        let next = (self.tab.index() + 1) % Tab::ALL.len();
        self.tab = Tab::ALL[next];
        self.reset_detail_scrolls();
    }

    fn select_previous_tab(&mut self) {
        let count = Tab::ALL.len();
        let previous = (self.tab.index() + count - 1) % count;
        self.tab = Tab::ALL[previous];
        self.reset_detail_scrolls();
    }

    fn select_tab(&mut self, digit: char) {
        let index = digit as usize - '1' as usize;
        if let Some(tab) = Tab::ALL.get(index) {
            self.tab = *tab;
            self.reset_detail_scrolls();
        }
    }

    fn move_down(&mut self) {
        match self.tab {
            Tab::Services => {
                let count = self.visible_services().len();
                if count > 0 {
                    self.selected = (self.selected + 1).min(count - 1);
                }
                self.service_detail_scroll = 0;
            }
            Tab::Autostart => {
                let count = self.autostart_entries().len();
                if count > 0 {
                    self.autostart_selected = (self.autostart_selected + 1).min(count - 1);
                }
                self.autostart_detail_scroll = 0;
            }
            Tab::Profiles => {
                let count = self.profile_count();
                if count > 0 {
                    self.profiles_selected = (self.profiles_selected + 1).min(count - 1);
                }
                self.profile_detail_scroll = 0;
            }
            Tab::Backups => {
                let count = self.backups().len();
                if count > 0 {
                    self.backups_selected = (self.backups_selected + 1).min(count - 1);
                }
                self.backup_detail_scroll = 0;
            }
            Tab::Analysis => self.scroll_analysis(1),
        }
    }

    fn move_up(&mut self) {
        match self.tab {
            Tab::Services => {
                self.selected = self.selected.saturating_sub(1);
                self.service_detail_scroll = 0;
            }
            Tab::Autostart => {
                self.autostart_selected = self.autostart_selected.saturating_sub(1);
                self.autostart_detail_scroll = 0;
            }
            Tab::Profiles => {
                self.profiles_selected = self.profiles_selected.saturating_sub(1);
                self.profile_detail_scroll = 0;
            }
            Tab::Backups => {
                self.backups_selected = self.backups_selected.saturating_sub(1);
                self.backup_detail_scroll = 0;
            }
            Tab::Analysis => self.scroll_analysis(-1),
        }
    }

    fn page_down(&mut self) {
        match self.tab {
            Tab::Analysis => self.scroll_analysis(10),
            _ => self.scroll_detail(DETAIL_SCROLL_PAGE),
        }
    }

    fn page_up(&mut self) {
        match self.tab {
            Tab::Analysis => self.scroll_analysis(-10),
            _ => self.scroll_detail(-DETAIL_SCROLL_PAGE),
        }
    }

    fn scroll_detail(&mut self, delta: i32) {
        match self.tab {
            Tab::Services => self.scroll_service_detail(delta),
            Tab::Profiles => self.scroll_profile_detail(delta),
            Tab::Autostart => self.scroll_autostart_detail(delta),
            Tab::Backups => self.scroll_backup_detail(delta),
            Tab::Analysis => {}
        }
    }

    fn scroll_service_detail(&mut self, delta: i32) {
        scroll_by(
            &mut self.service_detail_scroll,
            self.service_detail_max_scroll.get(),
            delta,
        );
    }

    fn scroll_profile_detail(&mut self, delta: i32) {
        scroll_by(
            &mut self.profile_detail_scroll,
            self.profile_detail_max_scroll.get(),
            delta,
        );
    }

    fn scroll_autostart_detail(&mut self, delta: i32) {
        scroll_by(
            &mut self.autostart_detail_scroll,
            self.autostart_detail_max_scroll.get(),
            delta,
        );
    }

    fn scroll_backup_detail(&mut self, delta: i32) {
        scroll_by(
            &mut self.backup_detail_scroll,
            self.backup_detail_max_scroll.get(),
            delta,
        );
    }

    fn scroll_analysis(&mut self, delta: i32) {
        scroll_by(
            &mut self.analysis_scroll,
            self.analysis_max_scroll.get(),
            delta,
        );
    }

    fn reset_detail_scrolls(&mut self) {
        self.service_detail_scroll = 0;
        self.profile_detail_scroll = 0;
        self.autostart_detail_scroll = 0;
        self.backup_detail_scroll = 0;
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

fn spawn_command_worker(
    sender: Sender<CommandOutcome>,
    work: impl FnOnce() -> CommandOutcome + Send + 'static,
) {
    // A worker that panics must still clear the app's running flag: report an
    // error through the same channel instead of leaving every action blocked.
    thread::spawn(move || {
        let outcome =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| {
                CommandOutcome::Message(Err(i18n::t("tui_worker_failed").to_string()))
            });
        let _ = sender.send(outcome);
    });
}

fn journal_outcome(unit: &str, result: Result<String, String>) -> CommandOutcome {
    match result {
        Ok(text) => CommandOutcome::Info {
            title: i18n::fill(i18n::t("tui_title_log"), &[unit]),
            lines: text.lines().map(str::to_string).collect(),
        },
        Err(error) => CommandOutcome::Message(Err(error)),
    }
}

fn execute_pending(pending: Pending, password: &str) -> CommandOutcome {
    match pending {
        Pending::Action(action, unit) => {
            CommandOutcome::Message(privilege::systemctl(action, &unit, password))
        }
        Pending::Bulk { plan, states } | Pending::ApplyProfile { plan, states } => {
            CommandOutcome::Message(backups::create(states).and_then(|_| run_plan(&plan, password)))
        }
        Pending::RemoveAutostart { path, .. } => {
            CommandOutcome::Message(autostart::remove(&path).map(|trash| {
                i18n::fill(
                    i18n::t("tui_autostart_removed"),
                    &[&trash.display().to_string()],
                )
            }))
        }
        Pending::AddAutostart { name, command } => CommandOutcome::Message(
            autostart::add(&name, &command)
                .map(|path| i18n::fill(i18n::t("tui_created"), &[&path.display().to_string()])),
        ),
        Pending::RestoreBackup(plan) => CommandOutcome::Message(run_plan(&plan, password)),
        Pending::RemoveBackup { path, .. } => {
            CommandOutcome::Message(backups::remove(&path).map(|trash| {
                i18n::fill(
                    i18n::t("tui_backup_deleted"),
                    &[&trash.display().to_string()],
                )
            }))
        }
        Pending::RemoveCustomProfile { path, .. } => {
            CommandOutcome::Message(custom_profiles::remove(&path).map(|trash| {
                i18n::fill(
                    i18n::t("custom_profile_deleted"),
                    &[&trash.display().to_string()],
                )
            }))
        }
        Pending::CreateBackup(states) => CommandOutcome::Message(
            backups::create(states)
                .map(|backup| i18n::fill(i18n::t("tui_saved_backup"), &[&backup.name])),
        ),
        Pending::Journal(unit) => {
            journal_outcome(&unit, system::journal_privileged(&unit, 200, password))
        }
    }
}

fn ctrl_c(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c')
}

fn trash_dir_display() -> String {
    config::trash_dir()
        .map(|dir| dir.display().to_string())
        .unwrap_or_else(|| i18n::t("unknown").to_string())
}

fn scroll_by(scroll: &mut u16, max: u16, delta: i32) {
    let current = (*scroll).min(max);
    *scroll = (i32::from(current) + delta).clamp(0, i32::from(max)) as u16;
}

fn rect_contains(rect: Rect, column: u16, row: u16) -> bool {
    column >= rect.x
        && column < rect.x.saturating_add(rect.width)
        && row >= rect.y
        && row < rect.y.saturating_add(rect.height)
}

fn row_index(rect: Rect, offset: u16, column: u16, row: u16) -> Option<usize> {
    if !rect_contains(rect, column, row) || rect.height < 3 {
        return None;
    }
    let rows_top = rect.y.saturating_add(2);
    let rows_bottom = rect.y.saturating_add(rect.height).saturating_sub(1);
    if row < rows_top || row >= rows_bottom {
        return None;
    }
    Some(offset as usize + (row - rows_top) as usize)
}

fn tab_at_column(column: u16, area: Rect) -> Option<Tab> {
    if !rect_contains(area, column, area.y) {
        return None;
    }
    let mut x = area.x;
    for (index, tab) in Tab::ALL.iter().enumerate() {
        let title_width = tab.title().chars().count() as u16;
        let start = x;
        x = x.saturating_add(1 + title_width + 1);
        if column >= start && column < x {
            return Some(*tab);
        }
        if index + 1 < Tab::ALL.len() {
            x = x.saturating_add(1);
        }
    }
    None
}

fn labelled(label: &str, value: &str) -> String {
    format!("  {label:<16} {value}")
}

fn is_masked_state(enabled: &str, sub: &str) -> bool {
    matches!(enabled, "masked" | "masked-runtime") || matches!(sub, "masked" | "masked-runtime")
}

pub(crate) fn is_locked_enabled_state(enabled: &str) -> bool {
    matches!(
        enabled,
        "static" | "indirect" | "masked" | "masked-runtime" | "generated"
    )
}

fn available_actions_for(service: &Service) -> Vec<Action> {
    let enabled = service.enabled.as_str();
    let masked = is_masked_state(enabled, &service.sub);
    let locked = is_locked_enabled_state(enabled);
    let transitioning = matches!(service.active.as_str(), "activating" | "deactivating");

    Action::ALL
        .into_iter()
        .filter(|action| match action {
            Action::Enable => !locked && !profiles::is_enabled(enabled),
            Action::Disable => !locked && profiles::is_enabled(enabled),
            Action::EnableAndStart => {
                !locked
                    && !masked
                    && !transitioning
                    && !profiles::is_enabled(enabled)
                    && service.active != "active"
            }
            Action::Start => !masked && !transitioning && service.active != "active",
            Action::Stop => !masked && !transitioning && service.active == "active",
            Action::DisableAndStop => {
                !locked && profiles::is_enabled(enabled) && service.active == "active"
            }
            Action::Mask => !masked,
            Action::Unmask => masked,
        })
        .collect()
}

fn report_path_in(dir: &std::path::Path) -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    crate::file::unique_path(dir, &format!("boot-report-{seconds}"), "txt")
        .display()
        .to_string()
}

fn parse_delay(input: &str) -> Option<u32> {
    let delay = input.trim().parse::<u32>().ok()?;
    Some(delay.min(MAX_DELAY))
}

fn run_plan(plan: &profiles::Plan, password: &str) -> Result<String, String> {
    run_plan_with(plan, password, privilege::systemctl_many)
}

fn run_plan_with(
    plan: &profiles::Plan,
    password: &str,
    mut run: impl FnMut(&str, &[&str], &str) -> Result<String, String>,
) -> Result<String, String> {
    let steps: [(&str, &str, &[String]); 6] = [
        ("unmask", "tui_plan_unmask", &plan.unmask),
        ("enable", "tui_plan_enable", &plan.enable),
        ("start", "tui_plan_start", &plan.start),
        ("disable", "tui_plan_disable", &plan.disable),
        ("mask", "tui_plan_mask", &plan.mask),
        ("stop", "tui_plan_stop", &plan.stop),
    ];
    let mut completed: Vec<&str> = Vec::new();

    for (verb, label_key, units) in steps {
        if units.is_empty() {
            continue;
        }
        let names: Vec<&str> = units.iter().map(String::as_str).collect();
        match run(verb, &names, password) {
            Ok(_) => completed.push(i18n::t(label_key)),
            Err(error) => {
                let done = if completed.is_empty() {
                    i18n::t("tui_plan_none").to_string()
                } else {
                    completed.join(", ")
                };
                return Err(i18n::fill(
                    i18n::t("tui_plan_failed"),
                    &[i18n::t(label_key), &error, &done],
                ));
            }
        }
    }

    Ok(i18n::t("tui_done").to_string())
}

#[cfg(test)]
mod tests;
