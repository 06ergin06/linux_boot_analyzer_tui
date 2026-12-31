use super::*;
use crate::system::{BlameEntry, BootSummary, Service, SystemInfo};
use crossterm::event::KeyModifiers;

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn typed(text: &str) -> Vec<KeyEvent> {
    text.chars().map(|c| press(KeyCode::Char(c))).collect()
}

fn app_with_services() -> App {
    let mut app = App::new();
    app.tab = Tab::Services;
    app.loading = false;
    app.data = Some(SystemData {
        info: SystemInfo {
            os: "Test".to_string(),
            kernel: "6.1.0".to_string(),
            ram: "8 GB".to_string(),
            uptime: "1m".to_string(),
        },
        boot: Err("n/a".to_string()),
        blame: Ok(vec![BlameEntry {
            time: "3.000s".to_string(),
            name: "b.service".to_string(),
        }]),
        services: Ok(vec![
            Service {
                name: "b.service".to_string(),
                active: "active".to_string(),
                sub: "running".to_string(),
                description: "Beta".to_string(),
                enabled: "enabled".to_string(),
            },
            Service {
                name: "a.service".to_string(),
                active: "inactive".to_string(),
                sub: "dead".to_string(),
                description: "Alpha".to_string(),
                enabled: "disabled".to_string(),
            },
        ]),
        services_warning: None,
        autostart: Ok(vec![AutostartEntry {
            path: PathBuf::from("/tmp/example.desktop"),
            name: "Example".to_string(),
            exec: "example".to_string(),
            comment: String::new(),
            icon: "system-run".to_string(),
            delay: 0,
            enabled: true,
        }]),
        backups: Ok(Vec::new()),
        custom_profiles: Ok(Vec::new()),
    });
    app.service_type_filter = ServiceTypeFilter::All;
    app.cached_credentials = || false;
    app
}

fn service(name: &str) -> Service {
    Service {
        name: name.to_string(),
        active: "inactive".to_string(),
        sub: "dead".to_string(),
        description: String::new(),
        enabled: "disabled".to_string(),
    }
}

fn data_with_services(services: Vec<Service>, blame: Vec<BlameEntry>) -> SystemData {
    SystemData {
        info: SystemInfo {
            os: "Test".to_string(),
            kernel: "6.1.0".to_string(),
            ram: "8 GB".to_string(),
            uptime: "1m".to_string(),
        },
        boot: Err("n/a".to_string()),
        blame: Ok(blame),
        services: Ok(services),
        services_warning: None,
        autostart: Ok(Vec::new()),
        backups: Ok(Vec::new()),
        custom_profiles: Ok(Vec::new()),
    }
}

fn add_device(app: &mut App) {
    if let Some(data) = app.data.as_mut()
        && let Ok(services) = &mut data.services
    {
        services.push(Service {
            name: "dev-sda.device".to_string(),
            active: "active".to_string(),
            sub: "plugged".to_string(),
            description: "Disk".to_string(),
            enabled: "unknown".to_string(),
        });
    }
}

fn add_service_with(app: &mut App, name: &str, active: &str, sub: &str, enabled: &str) {
    if let Some(data) = app.data.as_mut()
        && let Ok(services) = &mut data.services
    {
        services.push(Service {
            name: name.to_string(),
            active: active.to_string(),
            sub: sub.to_string(),
            description: String::new(),
            enabled: enabled.to_string(),
        });
    }
}

fn select_service_named(app: &mut App, name: &str) {
    let index = app
        .visible_services()
        .iter()
        .position(|service| service.name == name)
        .expect("visible service");
    app.selected = index;
}

fn add_backup(app: &mut App) {
    if let Some(data) = app.data.as_mut() {
        data.backups = Ok(vec![Backup {
            name: "backup-1".to_string(),
            timestamp: "2026-01-01 10:00".to_string(),
            path: PathBuf::from("/tmp/backup-1.json"),
            services: BTreeMap::from([("cups.service".to_string(), "disabled".to_string())]),
        }]);
    }
}

fn add_cups(app: &mut App) {
    if let Some(data) = app.data.as_mut()
        && let Ok(services) = &mut data.services
    {
        services.push(Service {
            name: "cups.service".to_string(),
            active: "inactive".to_string(),
            sub: "dead".to_string(),
            description: "Printing".to_string(),
            enabled: "enabled".to_string(),
        });
    }
}

fn add_optimizable(app: &mut App) {
    if let Some(data) = app.data.as_mut() {
        if let Ok(services) = &mut data.services {
            services.push(Service {
                name: "cups.service".to_string(),
                active: "active".to_string(),
                sub: "running".to_string(),
                description: "Printing".to_string(),
                enabled: "enabled".to_string(),
            });
        }
        if let Ok(blame) = &mut data.blame {
            blame.push(BlameEntry {
                time: "1.500s".to_string(),
                name: "cups.service".to_string(),
            });
        }
    }
}

#[test]
fn starts_on_the_analysis_tab() {
    let app = App::new();
    assert_eq!(app.tab, Tab::Analysis);
    assert!(!app.should_quit);
    assert!(app.loading);
}

#[test]
fn defaults_show_all_services_sorted_by_boot_time() {
    let app = App::new();
    assert_eq!(app.service_type_filter, ServiceTypeFilter::All);
    assert_eq!(app.sort, SortBy::BootTime);
    assert_eq!(app.view, ServiceView::Services);
}

#[test]
fn tab_cycles_forward_and_wraps() {
    let mut app = App::new();
    for expected in [
        Tab::Services,
        Tab::Autostart,
        Tab::Profiles,
        Tab::Backups,
        Tab::Analysis,
    ] {
        app.handle_key(press(KeyCode::Tab));
        assert_eq!(app.tab, expected);
    }
}

#[test]
fn shift_tab_cycles_backward_and_wraps() {
    let mut app = App::new();
    app.handle_key(press(KeyCode::BackTab));
    assert_eq!(app.tab, Tab::Backups);
}

#[test]
fn number_keys_jump_straight_to_a_tab() {
    let mut app = App::new();
    app.handle_key(press(KeyCode::Char('3')));
    assert_eq!(app.tab, Tab::Autostart);
    app.handle_key(press(KeyCode::Char('5')));
    assert_eq!(app.tab, Tab::Backups);
}

#[test]
fn arrow_keys_never_switch_tabs() {
    let mut app = App::new();
    app.handle_key(press(KeyCode::Right));
    app.handle_key(press(KeyCode::Left));
    assert_eq!(app.tab, Tab::Analysis);
}

#[test]
fn arrows_and_v_cycle_the_unit_view_on_the_services_tab() {
    let mut app = app_with_services();
    add_device(&mut app);
    assert_eq!(app.view, ServiceView::Services);
    app.selected = 1;

    app.handle_key(press(KeyCode::Right));
    assert_eq!(app.view, ServiceView::Others);
    app.handle_key(press(KeyCode::Left));
    assert_eq!(app.view, ServiceView::Services);
    assert_eq!(app.selected, 0);

    app.handle_key(press(KeyCode::Char('v')));
    assert_eq!(app.view, ServiceView::Others);
}

#[test]
fn the_unit_view_splits_services_and_devices() {
    let mut app = app_with_services();
    add_device(&mut app);

    assert_eq!(app.view_total(), 2);
    app.view = ServiceView::Devices;
    assert_eq!(app.view_total(), 1);
    let names: Vec<&str> = app
        .visible_services()
        .iter()
        .map(|service| service.name.as_str())
        .collect();
    assert_eq!(names, ["dev-sda.device"]);
}

#[test]
fn device_units_cannot_be_managed() {
    let mut app = app_with_services();
    add_device(&mut app);
    app.view = ServiceView::Devices;

    app.handle_key(press(KeyCode::Char('a')));

    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(
        app.message.as_deref(),
        Some("Device units cannot be managed from here.")
    );
}

#[test]
fn a_second_command_is_refused_while_one_runs() {
    let mut app = app_with_services();
    app.running = true;

    app.perform(Pending::RemoveBackup {
        name: "busy".to_string(),
        path: PathBuf::from("/tmp/opencode-busy-backup.json"),
    });

    assert!(app.running);
    assert_eq!(
        app.message.as_deref(),
        Some("A command is already running.")
    );
}

#[test]
fn q_quits_and_escape_does_not_quit_the_main_screen() {
    let mut app = App::new();
    app.handle_key(press(KeyCode::Esc));
    assert!(!app.should_quit);

    app.handle_key(press(KeyCode::Char('q')));
    assert!(app.should_quit);
}

#[test]
fn ctrl_c_quits_from_any_screen() {
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);

    let mut app = App::new();
    app.handle_key(ctrl_c);
    assert!(app.should_quit);

    let mut app = app_with_services();
    app.searching = true;
    app.handle_key(ctrl_c);
    assert!(app.should_quit);

    let mut app = app_with_services();
    app.overlay = Overlay::Confirm;
    app.handle_key(ctrl_c);
    assert!(app.should_quit);

    let mut app = app_with_services();
    app.too_small = true;
    app.handle_key(ctrl_c);
    assert!(app.should_quit);

    let mut app = app_with_services();
    app.handle_key(press(KeyCode::Char('c')));
    assert!(!app.should_quit);
}

#[test]
fn a_too_small_terminal_answers_only_the_quit_keys() {
    let mut app = app_with_services();
    app.too_small = true;

    let selected = app.selected;
    for key in typed("ajk/f5") {
        app.handle_key(key);
    }

    assert_eq!(app.overlay, Overlay::None);
    assert!(!app.searching);
    assert_eq!(app.selected, selected);
    assert_eq!(app.tab, Tab::Services);
    assert!(!app.should_quit);

    app.handle_key(press(KeyCode::Esc));
    assert!(!app.should_quit);

    app.handle_key(press(KeyCode::Char('q')));
    assert!(app.should_quit);
}

#[test]
fn row_selection_stays_put_without_data() {
    let mut app = App::new();
    app.handle_key(press(KeyCode::Down));
    assert_eq!(app.selected, 0);
}

#[test]
fn services_are_sorted_by_boot_time_by_default() {
    let app = app_with_services();
    let names: Vec<&str> = app
        .visible_services()
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(names, ["b.service", "a.service"]);
}

#[test]
fn boot_time_sort_handles_minute_durations() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.blame = Ok(vec![
            BlameEntry {
                time: "1min 52.659s".to_string(),
                name: "b.service".to_string(),
            },
            BlameEntry {
                time: "16.218s".to_string(),
                name: "a.service".to_string(),
            },
        ]);
    }

    let names: Vec<&str> = app
        .visible_services()
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(names, ["b.service", "a.service"]);
}

#[test]
fn sorting_by_name_is_alphabetical() {
    let mut app = app_with_services();
    app.sort = SortBy::Name;
    let names: Vec<&str> = app
        .visible_services()
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(names, ["a.service", "b.service"]);
}

#[test]
fn sorting_by_name_ignores_letter_case() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.services = Ok(vec![
            service("NetworkManager.service"),
            service("ModemManager.service"),
            service("accounts-daemon.service"),
            service("NetworkManager-wait-online.service"),
        ]);
    }
    app.sort = SortBy::Name;
    let names: Vec<&str> = app
        .visible_services()
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "accounts-daemon.service",
            "ModemManager.service",
            "NetworkManager-wait-online.service",
            "NetworkManager.service",
        ]
    );
}

#[test]
fn s_cycles_the_sort_order() {
    let mut app = app_with_services();
    app.handle_key(press(KeyCode::Char('s')));
    assert_eq!(app.sort, SortBy::Name);
}

#[test]
fn the_suggestion_filter_hides_units_outside_the_knowledge_base() {
    let mut app = app_with_services();
    app.service_type_filter = ServiceTypeFilter::Suggestion;
    assert!(app.visible_services().is_empty());
}

#[test]
fn arrow_keys_move_through_search_results_while_typing() {
    let mut app = app_with_services();
    app.handle_key(press(KeyCode::Char('/')));
    for key in typed("service") {
        app.handle_key(key);
    }
    assert!(app.searching);
    assert_eq!(app.query, "service");
    assert_eq!(app.visible_services().len(), 2);
    assert_eq!(app.selected, 0);

    app.handle_key(press(KeyCode::Down));
    assert_eq!(app.selected, 1);
    assert!(app.searching);

    app.handle_key(press(KeyCode::Up));
    assert_eq!(app.selected, 0);

    app.handle_key(press(KeyCode::Down));
    app.handle_key(press(KeyCode::Enter));
    assert!(!app.searching);
    assert_eq!(app.query, "service");
    assert_eq!(app.selected, 1);

    app.handle_key(press(KeyCode::Down));
    assert_eq!(app.selected, 1);
    app.handle_key(press(KeyCode::Up));
    assert_eq!(app.selected, 0);
}

#[test]
fn typing_another_search_character_resets_the_selection() {
    let mut app = app_with_services();
    app.handle_key(press(KeyCode::Char('/')));
    for key in typed("service") {
        app.handle_key(key);
    }
    app.handle_key(press(KeyCode::Down));
    assert_eq!(app.selected, 1);

    app.handle_key(press(KeyCode::Char('x')));
    assert_eq!(app.query, "servicex");
    assert_eq!(app.selected, 0);
    assert!(app.searching);
}

#[test]
fn typing_a_query_filters_services() {
    let mut app = app_with_services();
    app.handle_key(press(KeyCode::Char('/')));
    assert!(app.searching);
    for key in typed("alpha") {
        app.handle_key(key);
    }
    let names: Vec<&str> = app
        .visible_services()
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(names, ["a.service"]);
}

#[test]
fn escape_clears_the_search_query() {
    let mut app = app_with_services();
    app.handle_key(press(KeyCode::Char('/')));
    app.handle_key(press(KeyCode::Char('x')));
    app.handle_key(press(KeyCode::Esc));
    assert!(!app.searching);
    assert!(app.query.is_empty());
}

#[test]
fn action_flow_confirms_then_asks_for_a_password() {
    let mut app = app_with_services();
    select_service_named(&mut app, "b.service");
    app.handle_key(press(KeyCode::Char('a')));
    assert_eq!(app.overlay, Overlay::Menu);

    app.handle_key(press(KeyCode::Enter));
    assert_eq!(app.overlay, Overlay::Confirm);
    assert_eq!(app.confirmation_prompt(), "Disable b.service at boot?");

    app.handle_key(press(KeyCode::Char('y')));
    assert_eq!(app.overlay, Overlay::Password);
    assert!(app.pending.is_some());
}

#[test]
fn available_actions_follow_the_unit_state() {
    let mut app = app_with_services();
    add_service_with(&mut app, "masked.service", "inactive", "dead", "masked");
    add_service_with(
        &mut app,
        "starting.service",
        "activating",
        "start",
        "enabled",
    );
    add_service_with(&mut app, "static.service", "inactive", "dead", "static");
    app.service_type_filter = ServiceTypeFilter::All;

    select_service_named(&mut app, "b.service");
    assert_eq!(
        app.available_actions(),
        vec![
            Action::Disable,
            Action::Stop,
            Action::DisableAndStop,
            Action::Mask
        ]
    );

    select_service_named(&mut app, "a.service");
    assert_eq!(
        app.available_actions(),
        vec![
            Action::Enable,
            Action::EnableAndStart,
            Action::Start,
            Action::Mask
        ]
    );

    select_service_named(&mut app, "masked.service");
    assert_eq!(app.available_actions(), vec![Action::Unmask]);

    select_service_named(&mut app, "starting.service");
    assert_eq!(app.available_actions(), vec![Action::Disable, Action::Mask]);

    select_service_named(&mut app, "static.service");
    assert_eq!(app.available_actions(), vec![Action::Start, Action::Mask]);
}

#[test]
fn enable_and_start_is_offered_and_confirmed_for_a_stopped_disabled_unit() {
    let mut app = app_with_services();
    select_service_named(&mut app, "a.service");

    app.handle_key(press(KeyCode::Char('a')));
    app.handle_key(press(KeyCode::Down));
    app.handle_key(press(KeyCode::Enter));

    assert_eq!(app.overlay, Overlay::Confirm);
    assert_eq!(
        app.confirmation_prompt(),
        "Enable a.service at boot and start it now?"
    );
}

#[test]
fn disable_and_stop_is_offered_and_confirmed_for_an_active_enabled_unit() {
    let mut app = app_with_services();
    select_service_named(&mut app, "b.service");

    app.handle_key(press(KeyCode::Char('a')));
    app.handle_key(press(KeyCode::Down));
    app.handle_key(press(KeyCode::Down));
    app.handle_key(press(KeyCode::Enter));

    assert_eq!(app.overlay, Overlay::Confirm);
    assert_eq!(
        app.confirmation_prompt(),
        "Disable b.service at boot and stop it now?"
    );
}

#[test]
fn reload_keeps_the_selected_unit_when_it_is_still_visible() {
    let mut app = app_with_services();
    app.selected = 1;
    assert_eq!(
        app.selected_service().map(|service| service.name.as_str()),
        Some("a.service")
    );

    let data = data_with_services(
        vec![service("a.service"), service("b.service")],
        vec![BlameEntry {
            time: "5.000s".to_string(),
            name: "a.service".to_string(),
        }],
    );
    let (sender, receiver) = std::sync::mpsc::channel();
    sender
        .send(LoaderMessage {
            generation: 0,
            data: Ok(data),
        })
        .expect("send data");

    app.poll_data(&receiver);

    assert_eq!(app.selected, 0);
    assert_eq!(
        app.selected_service().map(|service| service.name.as_str()),
        Some("a.service")
    );
}

#[test]
fn reload_clamps_the_selection_when_the_visible_list_shrinks() {
    let mut app = app_with_services();
    app.selected = 1;

    let data = data_with_services(vec![service("only.service")], Vec::new());
    let (sender, receiver) = std::sync::mpsc::channel();
    sender
        .send(LoaderMessage {
            generation: 0,
            data: Ok(data),
        })
        .expect("send data");

    app.poll_data(&receiver);

    assert_eq!(app.selected, 0);
    assert_eq!(
        app.selected_service().map(|service| service.name.as_str()),
        Some("only.service")
    );
}

#[test]
fn static_units_offer_mask_instead_of_disable() {
    let mut app = app_with_services();
    add_service_with(&mut app, "static.service", "active", "exited", "static");
    app.service_type_filter = ServiceTypeFilter::All;
    select_service_named(&mut app, "static.service");

    app.handle_key(press(KeyCode::Char('a')));
    assert_eq!(app.overlay, Overlay::Menu);
    assert_eq!(app.available_actions(), vec![Action::Stop, Action::Mask]);

    app.handle_key(press(KeyCode::Down));
    app.handle_key(press(KeyCode::Enter));
    assert_eq!(app.overlay, Overlay::Confirm);
    assert_eq!(app.confirmation_prompt(), "Mask static.service?");
}

#[test]
fn a_panicking_worker_reports_an_error() {
    let (sender, receiver) = std::sync::mpsc::channel();
    spawn_command_worker(sender, || panic!("boom"));

    let outcome = receiver
        .recv_timeout(std::time::Duration::from_secs(2))
        .expect("worker outcome");

    match outcome {
        CommandOutcome::Message(Err(message)) => {
            assert_eq!(message, "Background task failed unexpectedly");
        }
        _ => panic!("expected an error message"),
    }
}

#[test]
fn an_unreadable_journal_asks_for_a_password() {
    let mut app = app_with_services();
    app.running = true;
    app.command_tx
        .send(CommandOutcome::JournalNeedsPassword(
            "b.service".to_string(),
        ))
        .expect("send outcome");

    app.poll_command();

    assert!(!app.running);
    assert_eq!(app.overlay, Overlay::Password);
    assert!(matches!(
        app.pending.as_ref(),
        Some(Pending::Journal(unit)) if unit == "b.service"
    ));
}

#[test]
fn a_failed_command_requests_a_reload() {
    let mut app = app_with_services();
    app.running = true;
    app.command_tx
        .send(CommandOutcome::Message(Err("boom".to_string())))
        .expect("send outcome");

    app.poll_command();

    assert!(!app.running);
    assert!(app.reload_requested);
    assert_eq!(app.level, Level::Error);
    assert_eq!(app.message.as_deref(), Some("boom"));
}

#[test]
fn run_plan_reports_completed_steps_when_a_step_fails() {
    let plan = profiles::Plan {
        enable: vec!["a.service".to_string()],
        start: vec!["a.service".to_string()],
        disable: Vec::new(),
        stop: Vec::new(),
        unmask: Vec::new(),
        mask: Vec::new(),
    };
    let mut calls = Vec::new();

    let error = run_plan_with(&plan, "", |verb, units, _| {
        calls.push((
            verb.to_string(),
            units
                .iter()
                .map(|unit| (*unit).to_string())
                .collect::<Vec<_>>(),
        ));
        if verb == "start" {
            Err("Failed to start a.service".to_string())
        } else {
            Ok(String::new())
        }
    })
    .expect_err("plan should fail");

    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1].0, "start");
    assert!(
        error.starts_with("start failed: Failed to start a.service"),
        "message was: {error}"
    );
    assert!(error.contains("completed: enable"), "message was: {error}");
}

#[test]
fn declining_a_confirmation_closes_the_overlay() {
    let mut app = app_with_services();
    app.handle_key(press(KeyCode::Char('a')));
    app.handle_key(press(KeyCode::Enter));
    app.handle_key(press(KeyCode::Char('n')));
    assert_eq!(app.overlay, Overlay::None);
    assert!(app.pending.is_none());
}

#[test]
fn info_pane_scrolls_and_closes() {
    let mut app = app_with_services();
    app.info = Some(InfoPane {
        title: "Log".to_string(),
        lines: (0..30).map(|index| index.to_string()).collect(),
        scroll: 0,
    });
    app.info_max_scroll.set(20);

    app.handle_key(press(KeyCode::Char('j')));
    assert_eq!(app.info.as_ref().map(|info| info.scroll), Some(1));

    app.handle_key(press(KeyCode::End));
    assert_eq!(app.info.as_ref().map(|info| info.scroll), Some(20));

    app.handle_key(press(KeyCode::PageUp));
    assert_eq!(app.info.as_ref().map(|info| info.scroll), Some(10));

    app.handle_key(press(KeyCode::Esc));
    assert!(app.info.is_none());
}

#[test]
fn quick_optimize_lists_safe_enabled_services() {
    let mut app = app_with_services();
    add_optimizable(&mut app);

    let optimizable = app.optimizable_services();
    assert_eq!(optimizable.len(), 1);
    assert_eq!(optimizable[0].name, "cups.service");
    assert!((optimizable[0].seconds - 1.5).abs() < 1e-9);
}

#[test]
fn quick_optimize_asks_for_confirmation_on_the_analysis_tab() {
    let mut app = app_with_services();
    add_optimizable(&mut app);
    app.tab = Tab::Analysis;

    app.handle_key(press(KeyCode::Char('o')));

    assert_eq!(app.overlay, Overlay::Confirm);
    assert_eq!(
        app.confirmation_prompt(),
        "Disable recommended services? (enable 0 · start 0 · disable 1 · stop 1)"
    );
    match app.pending.as_ref() {
        Some(Pending::Bulk { plan, states }) => {
            assert_eq!(plan.disable, vec!["cups.service".to_string()]);
            assert_eq!(plan.stop, vec!["cups.service".to_string()]);
            assert_eq!(
                states.get("cups.service").map(String::as_str),
                Some("enabled")
            );
        }
        _ => panic!("quick optimize should stage a bulk plan"),
    }
}

#[test]
fn quick_optimize_says_so_when_nothing_is_optimizable() {
    let mut app = app_with_services();
    app.tab = Tab::Analysis;

    app.handle_key(press(KeyCode::Char('o')));

    assert_eq!(app.overlay, Overlay::None);
    let message = app.message.clone().unwrap_or_default();
    assert!(
        message.contains("Nothing to optimize"),
        "message was: {message}"
    );
}

#[test]
fn export_report_writes_a_file_and_copies_it() {
    let mut app = app_with_services();
    app.tab = Tab::Analysis;
    let dir = std::env::temp_dir().join("opencode-report-test");
    let _ = std::fs::remove_dir_all(&dir);
    app.report_dir = Some(dir.clone());

    app.handle_key(press(KeyCode::Char('w')));

    let message = app.message.clone().unwrap_or_default();
    let path = message
        .strip_prefix("Report written to ")
        .and_then(|rest| rest.strip_suffix(" and copied to the clipboard"))
        .unwrap_or_default()
        .to_string();
    assert!(!path.is_empty(), "message was: {message}");

    let contents = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(contents.contains("BootFN Boot Analysis Report"));
    let _ = std::fs::remove_file(&path);

    assert_eq!(app.take_clipboard().as_deref(), Some(contents.as_str()));
    assert!(app.take_clipboard().is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_report_does_not_overwrite_an_existing_report() {
    let mut app = app_with_services();
    app.tab = Tab::Analysis;
    let dir = std::env::temp_dir().join("opencode-report-unique");
    let _ = std::fs::remove_dir_all(&dir);
    app.report_dir = Some(dir.clone());

    app.handle_key(press(KeyCode::Char('w')));
    let first = app.message.clone().unwrap_or_default();
    app.handle_key(press(KeyCode::Char('w')));
    let second = app.message.clone().unwrap_or_default();

    assert_ne!(first, second);
    let files = std::fs::read_dir(&dir).expect("report dir").count();
    assert_eq!(files, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn long_system_labels_keep_a_space_before_the_value() {
    for (label, value) in [("İşletim Sistemi:", "Linux"), ("Çalışma Süresi:", "1h")] {
        let line = labelled(label, value);
        assert!(
            line.contains(&format!("{label} ")),
            "label and value are glued together: {line:?}"
        );
        assert!(line.ends_with(value), "value clipped from {line:?}");
    }
}

#[test]
fn analysis_lines_summarise_the_snapshot() {
    let app = app_with_services();
    let text = app.analysis_lines().join("\n");
    assert!(text.contains("System"));
    assert!(text.contains("Slowest Services"));
    assert!(text.contains("Optimization"));
}

#[test]
fn boot_stages_use_the_translated_labels() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.boot = Ok(BootSummary {
            total: "18.9s".to_string(),
            detail: "Startup finished in 3.1s (firmware) + 2.2s (loader) \
                     + 1.1s (kernel) + 0.5s (initrd) + 12.0s (userspace)"
                .to_string(),
        });
    }

    let text = app.analysis_lines().join("\n");
    assert!(text.contains("Firmware: 3.1s"), "{text}");
    assert!(text.contains("Userspace: 12.0s"), "{text}");
    assert!(text.contains("(firmware)"), "{text}");
}

#[test]
fn report_includes_the_header_and_sections() {
    let app = app_with_services();
    let report = app.report();
    assert!(report.starts_with("BootFN Boot Analysis Report"));
    assert!(report.contains("Slowest Services"));
    assert!(report.ends_with("Generated by BootFN TUI\n"));
}

#[test]
fn autostart_entry_is_selectable() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;
    assert!(app.selected_autostart().is_some());

    app.handle_key(press(KeyCode::Down));
    assert_eq!(app.autostart_selected, 0);
}

#[test]
fn removing_an_autostart_entry_asks_for_confirmation() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;

    app.handle_key(press(KeyCode::Char('x')));

    assert_eq!(app.overlay, Overlay::Confirm);
    let prompt = app.confirmation_prompt();
    assert!(prompt.contains("Example"), "{prompt}");
    assert!(prompt.contains("/tmp/example.desktop"), "{prompt}");
}

#[test]
fn add_form_requires_a_name() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;

    app.handle_key(press(KeyCode::Char('n')));
    assert_eq!(app.overlay, Overlay::Form);

    app.handle_key(press(KeyCode::Enter));
    assert_eq!(app.message.as_deref(), Some("A name is required."));
}

#[test]
fn form_edits_the_active_field() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;
    app.handle_key(press(KeyCode::Char('n')));

    for key in typed("My App") {
        app.handle_key(key);
    }
    app.handle_key(press(KeyCode::Tab));
    for key in typed("myapp") {
        app.handle_key(key);
    }

    assert_eq!(app.form_values, ["My App", "myapp"]);
}

#[test]
fn export_report_copies_to_the_clipboard_when_writing_fails() {
    let mut app = app_with_services();
    app.tab = Tab::Analysis;

    app.write_report("/");

    assert_eq!(app.level, Level::Error);
    let message = app.message.clone().unwrap_or_default();
    assert!(
        message.contains("report copied to the clipboard"),
        "message was: {message}"
    );
    let copied = app.take_clipboard().unwrap_or_default();
    assert!(copied.contains("BootFN Boot Analysis Report"));
}

#[test]
fn profiles_savings_count_enabled_slow_services() {
    let mut app = app_with_services();
    add_optimizable(&mut app);

    assert!((app.profile_savings("minimum") - 1.5).abs() < 1e-9);
    assert_eq!(app.profile_savings("does-not-exist"), 0.0);
}

#[test]
fn backups_tab_stages_a_restore_from_a_restore_point() {
    let mut app = app_with_services();
    add_cups(&mut app);
    add_backup(&mut app);
    app.tab = Tab::Backups;

    app.handle_key(press(KeyCode::Char('d')));

    assert_eq!(app.overlay, Overlay::Confirm);
    assert!(
        app.confirmation_prompt()
            .starts_with("Restore this backup?"),
        "prompt was: {}",
        app.confirmation_prompt()
    );
}

#[test]
fn backups_tab_deletes_the_selected_restore_point() {
    let mut app = app_with_services();
    add_backup(&mut app);
    app.tab = Tab::Backups;

    app.handle_key(press(KeyCode::Char('x')));

    assert_eq!(app.overlay, Overlay::Confirm);
    let prompt = app.confirmation_prompt();
    assert!(prompt.contains("backup-1"), "{prompt}");
    assert!(prompt.contains("/tmp/backup-1.json"), "{prompt}");
    let trash = crate::config::trash_dir()
        .expect("trash dir")
        .display()
        .to_string();
    assert!(prompt.contains(&trash), "{prompt}");
}

#[test]
fn restore_points_are_not_touched_from_the_profiles_tab() {
    let mut app = app_with_services();
    add_backup(&mut app);
    app.tab = Tab::Profiles;

    for key in ['d', 'x'] {
        app.handle_key(press(KeyCode::Char(key)));
        assert_eq!(app.overlay, Overlay::None, "key {key} opened an overlay");
    }
}

#[test]
fn applying_a_profile_confirms_with_a_plan() {
    let mut app = app_with_services();
    app.tab = Tab::Profiles;

    add_cups(&mut app);

    app.profiles_selected = profiles::ids()
        .iter()
        .position(|profile| *profile == "minimum")
        .expect("minimum profile");
    assert_eq!(app.selected_profile(), Some("minimum"));
    let (enable, disable) = profiles::selections("minimum");
    let plan = app.build_plan(&enable, &disable);
    assert!(plan.disable.contains(&"cups.service".to_string()));

    app.handle_key(press(KeyCode::Char('a')));
    assert_eq!(app.overlay, Overlay::Confirm);
    assert!(app.confirmation_prompt().starts_with("Apply this profile?"));
    match app.pending.as_ref() {
        Some(Pending::ApplyProfile { states, .. }) => {
            assert_eq!(
                states.get("cups.service").map(String::as_str),
                Some("enabled")
            );
        }
        _ => panic!("applying a profile should snapshot the unit states"),
    }
}

fn add_custom_profile(app: &mut App, name: &str, services: &[(&str, &str)]) {
    if let Some(data) = app.data.as_mut() {
        data.custom_profiles = Ok(vec![CustomProfile {
            name: name.to_string(),
            services: services
                .iter()
                .map(|(unit, rule)| ((*unit).to_string(), (*rule).to_string()))
                .collect(),
            path: PathBuf::from("/tmp/custom-profile.json"),
        }]);
    }
}

#[test]
fn profile_navigation_spans_both_groups() {
    let mut app = app_with_services();
    add_custom_profile(&mut app, "Mine", &[("cups.service", "disable")]);
    app.tab = Tab::Profiles;

    for _ in 0..profiles::ids().len() {
        app.handle_key(press(KeyCode::Char('j')));
    }
    assert_eq!(app.profiles_selected, profiles::ids().len());
    assert_eq!(
        app.selected_custom_profile()
            .map(|profile| profile.name.as_str()),
        Some("Mine")
    );
    assert!(app.selected_profile().is_none());

    app.handle_key(press(KeyCode::Char('j')));
    assert_eq!(app.profiles_selected, app.profile_count() - 1);
}

#[test]
fn a_custom_profile_is_applied_through_the_same_confirmation() {
    let mut app = app_with_services();
    add_cups(&mut app);
    add_custom_profile(&mut app, "Mine", &[("cups.service", "disable")]);
    app.tab = Tab::Profiles;
    app.profiles_selected = profiles::ids().len();

    app.handle_key(press(KeyCode::Char('a')));

    assert_eq!(app.overlay, Overlay::Confirm);
    let prompt = app.confirmation_prompt();
    assert!(prompt.starts_with("Apply this profile?"), "{prompt}");
    assert!(prompt.contains("disable 1"), "{prompt}");
}

#[test]
fn deleting_a_custom_profile_asks_first() {
    let mut app = app_with_services();
    add_custom_profile(&mut app, "Mine", &[("cups.service", "disable")]);
    app.tab = Tab::Profiles;
    app.profiles_selected = profiles::ids().len();

    app.handle_key(press(KeyCode::Char('x')));

    assert_eq!(app.overlay, Overlay::Confirm);
    let prompt = app.confirmation_prompt();
    assert!(prompt.contains("Mine"), "{prompt}");
    assert!(prompt.contains("/tmp/custom-profile.json"), "{prompt}");
}

#[test]
fn built_in_profiles_are_never_deleted() {
    let mut app = app_with_services();
    add_custom_profile(&mut app, "Mine", &[("cups.service", "disable")]);
    app.tab = Tab::Profiles;

    app.handle_key(press(KeyCode::Char('x')));

    assert_eq!(app.overlay, Overlay::None);
    assert!(app.pending.is_none());
}

#[test]
fn the_new_profile_form_types_spaces_cycles_rules_and_resets_on_reopen() {
    let mut app = app_with_services();
    app.tab = Tab::Profiles;

    app.handle_key(press(KeyCode::Char('n')));
    assert_eq!(app.overlay, Overlay::ProfileForm);
    assert_eq!(app.profile_form_index, 0);

    app.handle_key(press(KeyCode::Enter));
    assert_eq!(app.overlay, Overlay::ProfileForm);
    assert_eq!(app.message.as_deref(), Some("Please enter a profile name."));

    for key in typed("My Profile") {
        app.handle_key(key);
    }
    assert_eq!(app.profile_name, "My Profile");

    app.handle_key(press(KeyCode::Enter));
    assert_eq!(app.overlay, Overlay::ProfileForm);
    assert_eq!(
        app.message.as_deref(),
        Some("Select at least one service rule.")
    );

    app.handle_key(press(KeyCode::Down));
    app.handle_key(press(KeyCode::Char(' ')));
    assert_eq!(
        app.profile_form_rules[0],
        custom_profiles::RuleChoice::Enable
    );
    app.handle_key(press(KeyCode::Char(' ')));
    assert_eq!(
        app.profile_form_rules[0],
        custom_profiles::RuleChoice::Disable
    );

    app.handle_key(press(KeyCode::Esc));
    app.handle_key(press(KeyCode::Char('n')));
    assert!(app.profile_name.is_empty());
    assert!(
        app.profile_form_rules
            .iter()
            .all(|rule| *rule == custom_profiles::RuleChoice::Skip)
    );
}

#[test]
fn the_profiles_tab_has_no_save_current_state_key() {
    let mut app = app_with_services();
    app.tab = Tab::Profiles;

    app.handle_key(press(KeyCode::Char('w')));

    assert_eq!(app.overlay, Overlay::None);
    assert!(app.message.is_none());
    assert!(app.clipboard.is_none());
}

#[test]
fn help_opens_in_the_info_pane() {
    let mut app = App::new();
    app.handle_key(press(KeyCode::Char('?')));

    let info = app.info.as_ref().expect("help pane");
    assert_eq!(info.title, "Help");
    assert!(info.lines.iter().any(|line| line.contains("switch tab")));
    assert!(info.lines.iter().any(|line| line.contains("jump straight")));
    assert!(
        info.lines
            .iter()
            .any(|line| line.contains("create a restore point from the current state"))
    );
}

#[test]
fn the_info_pane_closes_with_escape_or_q_only() {
    let mut app = app_with_services();
    app.info = Some(InfoPane {
        title: "Log".to_string(),
        lines: vec!["line".to_string()],
        scroll: 0,
    });

    app.handle_key(press(KeyCode::Char('l')));
    assert!(app.info.is_some());

    app.handle_key(press(KeyCode::Esc));
    assert!(app.info.is_none());
}

#[test]
fn profile_plan_skips_missing_and_locked_units() {
    let mut app = app_with_services();
    add_service_with(&mut app, "masked.service", "inactive", "dead", "masked");
    add_service_with(&mut app, "static.service", "active", "exited", "static");

    let enable = vec![
        "missing.service".to_string(),
        "masked.service".to_string(),
        "static.service".to_string(),
    ];
    let disable = vec![
        "missing.service".to_string(),
        "masked.service".to_string(),
        "static.service".to_string(),
        "b.service".to_string(),
    ];

    let plan = app.build_plan(&enable, &disable);

    assert!(plan.enable.is_empty(), "{plan:?}");
    assert!(plan.start.is_empty(), "{plan:?}");
    assert_eq!(plan.disable, ["b.service"]);
    assert_eq!(plan.stop, ["static.service", "b.service"]);
}

#[test]
fn plan_ignores_services_already_in_the_wanted_state() {
    let mut app = app_with_services();

    if let Some(data) = app.data.as_mut()
        && let Ok(services) = &mut data.services
    {
        services.push(Service {
            name: "cups.service".to_string(),
            active: "inactive".to_string(),
            sub: "dead".to_string(),
            description: "Printing".to_string(),
            enabled: "disabled".to_string(),
        });
    }

    let (enable, disable) = profiles::selections("minimum");
    let plan = app.build_plan(&enable, &disable);

    assert!(!plan.disable.contains(&"cups.service".to_string()));
    assert!(!plan.stop.contains(&"cups.service".to_string()));
}

#[test]
fn typed_delays_are_parsed_and_capped() {
    assert_eq!(parse_delay("12"), Some(12));
    assert_eq!(parse_delay(" 0 "), Some(0));
    assert_eq!(parse_delay("9999"), Some(600));
    assert_eq!(parse_delay(""), None);
    assert_eq!(parse_delay("abc"), None);
}

#[test]
fn the_delay_prompt_opens_with_the_current_value() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;

    app.handle_key(press(KeyCode::Char('d')));

    assert_eq!(app.overlay, Overlay::Delay);
    assert_eq!(app.delay_input, "0");
}

#[test]
fn typing_replaces_the_prefilled_delay() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;
    app.handle_key(press(KeyCode::Char('d')));

    for key in typed("12") {
        app.handle_key(key);
    }
    assert_eq!(app.delay_input, "12");

    app.handle_key(press(KeyCode::Backspace));
    assert_eq!(app.delay_input, "1");

    app.handle_key(press(KeyCode::Esc));
    assert_eq!(app.overlay, Overlay::None);
}

#[test]
fn arrows_step_the_delay_by_one_second() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;
    app.handle_key(press(KeyCode::Char('d')));

    app.handle_key(press(KeyCode::Up));
    assert_eq!(app.delay_input, "1");
    app.handle_key(press(KeyCode::Up));
    assert_eq!(app.delay_input, "2");
    app.handle_key(press(KeyCode::Down));
    assert_eq!(app.delay_input, "1");

    for _ in 0..5 {
        app.handle_key(press(KeyCode::Down));
    }
    assert_eq!(app.delay_input, "0");
}

#[test]
fn an_empty_delay_is_rejected() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;
    app.handle_key(press(KeyCode::Char('d')));
    app.handle_key(press(KeyCode::Backspace));
    app.handle_key(press(KeyCode::Enter));

    assert_eq!(app.overlay, Overlay::Delay);
    assert_eq!(
        app.message.as_deref(),
        Some("Enter the delay as a whole number of seconds.")
    );
}

#[test]
fn saving_a_typed_delay_writes_the_entry() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;

    let path = std::env::temp_dir().join("opencode-delay-test.desktop");
    std::fs::write(&path, "[Desktop Entry]\nName=Example\nExec=example\n")
        .expect("temporary entry");
    if let Some(data) = app.data.as_mut()
        && let Ok(entries) = &mut data.autostart
        && let Some(entry) = entries.first_mut()
    {
        entry.path = path.clone();
    }

    app.handle_key(press(KeyCode::Char('d')));
    for key in typed("12") {
        app.handle_key(key);
    }
    app.handle_key(press(KeyCode::Enter));

    assert_eq!(app.overlay, Overlay::None);
    let contents = std::fs::read_to_string(&path).expect("written entry");
    assert!(
        contents.contains("X-GNOME-Autostart-Delay=12"),
        "{contents}"
    );
    assert!(contents.contains("sleep 12"), "{contents}");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn the_language_picker_opens_on_the_current_language() {
    let mut app = app_with_services();

    app.handle_key(press(KeyCode::Char('L')));

    assert_eq!(app.overlay, Overlay::Language);
    assert_eq!(app.language_index, 0);

    app.handle_key(press(KeyCode::Down));
    assert_eq!(app.language_index, 1);
    app.handle_key(press(KeyCode::Down));
    assert_eq!(app.language_index, 1);
    app.handle_key(press(KeyCode::Up));
    assert_eq!(app.language_index, 0);

    app.handle_key(press(KeyCode::Esc));
    assert_eq!(app.overlay, Overlay::None);
}

// There is deliberately no test that confirms a language: the language is
// process-wide state and libtest runs the tests in parallel, so switching it
// would leak into every other test. `i18n::ALL` is checked in `src/i18n.rs`.

#[test]
fn detail_scroll_steps_and_clamps_on_services_and_profiles() {
    let mut app = app_with_services();
    app.service_detail_max_scroll.set(10);

    app.handle_key(press(KeyCode::Char('J')));
    assert_eq!(app.service_detail_scroll, 1);
    app.handle_key(press(KeyCode::Char('K')));
    assert_eq!(app.service_detail_scroll, 0);
    app.handle_key(press(KeyCode::Char('K')));
    assert_eq!(app.service_detail_scroll, 0);

    app.handle_key(press(KeyCode::PageDown));
    assert_eq!(app.service_detail_scroll, DETAIL_SCROLL_PAGE as u16);
    app.handle_key(press(KeyCode::PageDown));
    assert_eq!(app.service_detail_scroll, 10);
    app.handle_key(press(KeyCode::Char('J')));
    assert_eq!(app.service_detail_scroll, 10);
    app.handle_key(press(KeyCode::PageUp));
    assert_eq!(app.service_detail_scroll, 10 - DETAIL_SCROLL_PAGE as u16);

    app.service_detail_scroll = 99;
    app.handle_key(press(KeyCode::Char('K')));
    assert_eq!(app.service_detail_scroll, 9);

    app.tab = Tab::Profiles;
    app.profile_detail_max_scroll.set(3);
    app.handle_key(press(KeyCode::Char('J')));
    assert_eq!(app.profile_detail_scroll, 1);
    app.handle_key(press(KeyCode::PageDown));
    assert_eq!(app.profile_detail_scroll, 3);
    app.handle_key(press(KeyCode::Char('K')));
    assert_eq!(app.profile_detail_scroll, 2);
}

#[test]
fn changing_selection_filters_reload_and_tabs_resets_detail_scroll() {
    let mut app = app_with_services();
    app.service_detail_max_scroll.set(10);

    app.service_detail_scroll = 4;
    app.handle_key(press(KeyCode::Down));
    assert_eq!(app.service_detail_scroll, 0);

    app.service_detail_scroll = 4;
    app.handle_key(press(KeyCode::Up));
    assert_eq!(app.service_detail_scroll, 0);

    for key in ['f', 't', 's', 'v'] {
        app.service_detail_scroll = 4;
        app.handle_key(press(KeyCode::Char(key)));
        assert_eq!(app.service_detail_scroll, 0, "{key}");
    }

    app.service_detail_scroll = 4;
    app.handle_key(press(KeyCode::Char('/')));
    app.handle_key(press(KeyCode::Char('a')));
    assert_eq!(app.service_detail_scroll, 0);
    app.handle_key(press(KeyCode::Enter));

    app.tab = Tab::Profiles;
    app.profile_detail_scroll = 4;
    app.handle_key(press(KeyCode::Down));
    assert_eq!(app.profile_detail_scroll, 0);

    app.service_detail_scroll = 4;
    app.profile_detail_scroll = 4;
    let data = data_with_services(vec![service("only.service")], Vec::new());
    let (sender, receiver) = std::sync::mpsc::channel();
    sender
        .send(LoaderMessage {
            generation: 0,
            data: Ok(data),
        })
        .expect("send data");
    app.poll_data(&receiver);
    assert_eq!(app.service_detail_scroll, 0);
    assert_eq!(app.profile_detail_scroll, 0);

    app.tab = Tab::Services;
    app.service_detail_scroll = 4;
    app.handle_key(press(KeyCode::Tab));
    assert_eq!(app.service_detail_scroll, 0);
    assert_eq!(app.tab, Tab::Autostart);
}

#[test]
fn detail_scroll_keys_do_not_touch_the_analysis_scroll() {
    let mut app = app_with_services();
    app.tab = Tab::Analysis;
    app.service_detail_max_scroll.set(10);
    app.analysis_max_scroll.set(30);

    app.handle_key(press(KeyCode::Char('J')));
    app.handle_key(press(KeyCode::Char('K')));
    assert_eq!(app.service_detail_scroll, 0);
    assert_eq!(app.analysis_scroll, 0);

    app.handle_key(press(KeyCode::PageDown));
    assert_eq!(app.service_detail_scroll, 0);
    assert_eq!(app.analysis_scroll, 10);

    app.analysis_scroll = 99;
    app.handle_key(press(KeyCode::Char('j')));
    assert_eq!(app.analysis_scroll, 30);
}

#[test]
fn reload_clamps_the_autostart_profile_and_backup_selections() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;
    app.autostart_selected = 5;
    app.profiles_selected = 9;
    app.backups_selected = 9;

    let mut data = data_with_services(vec![service("only.service")], Vec::new());
    data.autostart = Ok(vec![
        AutostartEntry {
            path: PathBuf::from("/tmp/one.desktop"),
            name: "One".to_string(),
            exec: "one".to_string(),
            comment: String::new(),
            icon: "system-run".to_string(),
            delay: 0,
            enabled: true,
        },
        AutostartEntry {
            path: PathBuf::from("/tmp/two.desktop"),
            name: "Two".to_string(),
            exec: "two".to_string(),
            comment: String::new(),
            icon: "system-run".to_string(),
            delay: 0,
            enabled: true,
        },
    ]);
    let (sender, receiver) = std::sync::mpsc::channel();
    sender
        .send(LoaderMessage {
            generation: 0,
            data: Ok(data),
        })
        .expect("send data");
    app.poll_data(&receiver);

    assert_eq!(app.autostart_selected, 1);
    assert_eq!(app.profiles_selected, crate::profiles::ids().len() - 1);
    assert_eq!(app.backups_selected, 0);
}

#[test]
fn a_confirmed_action_stays_pending_while_a_command_runs() {
    let mut app = app_with_services();
    app.password = Some("secret".to_string());
    app.running = true;
    select_service_named(&mut app, "b.service");
    app.handle_key(press(KeyCode::Char('a')));
    app.handle_key(press(KeyCode::Enter));
    assert_eq!(app.overlay, Overlay::Confirm);

    app.handle_key(press(KeyCode::Char('y')));

    assert_eq!(app.overlay, Overlay::Confirm);
    assert!(app.pending.is_some());
    assert_eq!(
        app.message.as_deref(),
        Some("A command is already running.")
    );
    assert!(app.running);

    app.handle_key(press(KeyCode::Esc));
    assert_eq!(app.overlay, Overlay::None);
    assert!(app.pending.is_none());
}

#[test]
fn stale_or_failed_loader_results_do_not_replace_the_current_data() {
    let mut app = app_with_services();
    assert_eq!(app.next_load_generation(), 1);
    assert_eq!(app.next_load_generation(), 2);
    let (sender, receiver) = std::sync::mpsc::channel();

    sender
        .send(LoaderMessage {
            generation: 1,
            data: Ok(data_with_services(
                vec![service("stale.service")],
                Vec::new(),
            )),
        })
        .expect("send stale data");
    app.poll_data(&receiver);
    assert!(
        app.visible_services()
            .iter()
            .any(|service| service.name == "b.service"),
        "the stale result must not replace the data"
    );
    assert!(
        !app.visible_services()
            .iter()
            .any(|service| service.name == "stale.service")
    );

    sender
        .send(LoaderMessage {
            generation: 2,
            data: Err("load failed".to_string()),
        })
        .expect("send failed load");
    app.poll_data(&receiver);
    assert_eq!(app.message.as_deref(), Some("load failed"));
    assert_eq!(app.level, Level::Error);
    assert!(!app.loading);
}

#[test]
fn search_and_filters_only_work_on_the_services_tab() {
    let mut app = app_with_services();
    app.tab = Tab::Analysis;
    let status = app.status_filter;
    let type_filter = app.service_type_filter;
    let sort = app.sort;

    app.handle_key(press(KeyCode::Char('/')));
    assert!(!app.searching);
    assert!(app.query.is_empty());
    for key in ['q', 'f', 't', 's'] {
        app.handle_key(press(KeyCode::Char(key)));
    }

    assert!(app.should_quit);
    assert_eq!(app.status_filter, status);
    assert_eq!(app.service_type_filter, type_filter);
    assert_eq!(app.sort, sort);
}

#[test]
fn a_unit_file_listing_warning_is_shown_in_the_status_and_analysis() {
    let mut app = app_with_services();
    let mut data = data_with_services(vec![service("only.service")], Vec::new());
    data.services_warning = Some("systemctl exited with an error: no bus".to_string());
    let (sender, receiver) = std::sync::mpsc::channel();
    sender
        .send(LoaderMessage {
            generation: 0,
            data: Ok(data),
        })
        .expect("send");

    app.poll_data(&receiver);

    assert_eq!(app.level, Level::Error);
    assert!(
        app.message
            .as_deref()
            .unwrap_or_default()
            .contains("Enabled states could not be read")
    );
    assert!(app.analysis_lines().join("\n").contains("no bus"));
}

#[test]
fn masked_runtime_units_are_treated_as_masked() {
    let mut app = app_with_services();
    add_service_with(
        &mut app,
        "runtime.service",
        "inactive",
        "dead",
        "masked-runtime",
    );
    select_service_named(&mut app, "runtime.service");

    assert_eq!(app.available_actions(), vec![Action::Unmask]);
    assert_eq!(
        app.selected_service()
            .map(|service| service.enabled.as_str()),
        Some("masked-runtime")
    );
}

#[test]
fn a_blame_error_replaces_the_optimal_system_message() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.blame = Err("systemctl exited with an error: no bus".to_string());
    }

    let text = app.analysis_lines().join("\n");

    assert!(text.contains("no bus"), "{text}");
    assert!(!text.contains("optimal state"), "{text}");
    assert!(app.optimizable_services().is_empty());
}

static CACHED_CREDENTIAL_CHECKS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

fn counting_cached_credentials() -> bool {
    CACHED_CREDENTIAL_CHECKS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    false
}

#[test]
fn cached_sudo_credentials_are_only_checked_for_password_prompts() {
    use std::sync::atomic::Ordering;
    let passwordless = [
        Pending::RemoveBackup {
            name: "x".to_string(),
            path: PathBuf::from("/tmp/x.json"),
        },
        Pending::RemoveAutostart {
            name: "x".to_string(),
            path: PathBuf::from("/tmp/x.desktop"),
        },
        Pending::AddAutostart {
            name: "x".to_string(),
            command: "x".to_string(),
        },
        Pending::RemoveCustomProfile {
            name: "x".to_string(),
            path: PathBuf::from("/tmp/x.json"),
        },
        Pending::CreateBackup(BTreeMap::new()),
    ];
    for pending in passwordless {
        assert!(!pending.needs_password());
        let mut app = app_with_services();
        app.cached_credentials = counting_cached_credentials;
        CACHED_CREDENTIAL_CHECKS.store(0, Ordering::SeqCst);
        assert!(!app.should_ask_for_password(pending.needs_password()));
        assert_eq!(CACHED_CREDENTIAL_CHECKS.load(Ordering::SeqCst), 0);
    }

    let passwordful = [
        Pending::Action(Action::Disable, "b.service".to_string()),
        Pending::Bulk {
            plan: profiles::Plan::default(),
            states: BTreeMap::new(),
        },
        Pending::ApplyProfile {
            plan: profiles::Plan::default(),
            states: BTreeMap::new(),
        },
        Pending::RestoreBackup(profiles::Plan::default()),
        Pending::Journal("b.service".to_string()),
    ];
    for pending in passwordful {
        assert!(pending.needs_password());
    }

    let mut app = app_with_services();
    app.cached_credentials = counting_cached_credentials;
    CACHED_CREDENTIAL_CHECKS.store(0, Ordering::SeqCst);
    app.pending = Some(Pending::Action(Action::Disable, "b.service".to_string()));
    app.run_pending();
    assert_eq!(CACHED_CREDENTIAL_CHECKS.load(Ordering::SeqCst), 1);
    assert_eq!(app.overlay, Overlay::Password);
}

#[test]
fn an_expired_password_is_forgotten_and_a_fresh_one_is_kept() {
    let mut app = app_with_services();
    app.password = Some("secret".to_string());
    app.password_at = Some(Instant::now());
    app.expire_password();
    assert_eq!(app.password.as_deref(), Some("secret"));

    app.password_at = Some(Instant::now() - PASSWORD_TTL - Duration::from_secs(1));
    app.expire_password();
    assert!(app.password.is_none());
    assert!(app.password_at.is_none());
}

#[test]
fn a_reload_resets_the_analysis_scroll() {
    let mut app = app_with_services();
    app.analysis_scroll = 12;
    let data = data_with_services(vec![service("only.service")], Vec::new());
    let (sender, receiver) = std::sync::mpsc::channel();
    sender
        .send(LoaderMessage {
            generation: 0,
            data: Ok(data),
        })
        .expect("send data");

    app.poll_data(&receiver);

    assert_eq!(app.analysis_scroll, 0);
}

#[test]
fn optimizable_services_print_time_before_name() {
    let mut app = app_with_services();
    add_optimizable(&mut app);

    let text = app.analysis_lines().join("\n");

    assert!(text.contains("    1.500s  cups.service"), "{text}");
}

#[test]
fn analysis_lists_only_service_units() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.blame = Ok(vec![
            BlameEntry {
                time: "3.000s".to_string(),
                name: "dev-sda.device".to_string(),
            },
            BlameEntry {
                time: "2.500s".to_string(),
                name: "systemd-sysext.socket".to_string(),
            },
            BlameEntry {
                time: "2.000s".to_string(),
                name: "b.service".to_string(),
            },
        ]);
    }

    let text = app.analysis_lines().join("\n");

    assert!(text.contains("b.service"), "{text}");
    assert!(!text.contains("dev-sda.device"), "{text}");
    assert!(!text.contains("systemd-sysext.socket"), "{text}");
}

#[test]
fn restoring_a_backup_ignores_unknown_states() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.backups = Ok(vec![Backup {
            name: "backup".to_string(),
            timestamp: "2026-01-01_00-00-00".to_string(),
            path: PathBuf::from("/tmp/backup.json"),
            services: BTreeMap::from([
                ("b.service".to_string(), "unknown".to_string()),
                ("a.service".to_string(), "enabled".to_string()),
            ]),
        }]);
    }
    app.tab = Tab::Backups;

    app.begin_restore_backup();

    match app.pending.as_ref() {
        Some(Pending::RestoreBackup(plan)) => {
            assert!(plan.disable.is_empty(), "{plan:?}");
            assert!(plan.stop.is_empty(), "{plan:?}");
            assert_eq!(plan.enable, ["a.service"]);
            assert_eq!(plan.start, ["a.service"]);
        }
        _ => panic!("expected a restore plan"),
    }
}

#[test]
fn restoring_a_backup_disables_units_the_backup_marks_disabled() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.backups = Ok(vec![Backup {
            name: "backup".to_string(),
            timestamp: "2026-01-01_00-00-00".to_string(),
            path: PathBuf::from("/tmp/backup.json"),
            services: BTreeMap::from([("b.service".to_string(), "disabled".to_string())]),
        }]);
    }
    app.tab = Tab::Backups;

    app.begin_restore_backup();

    match app.pending.as_ref() {
        Some(Pending::RestoreBackup(plan)) => {
            assert_eq!(plan.disable, ["b.service"]);
            assert_eq!(plan.stop, ["b.service"]);
            assert!(plan.enable.is_empty(), "{plan:?}");
        }
        _ => panic!("expected a restore plan"),
    }
}

#[test]
fn backup_and_profile_actions_need_service_data() {
    let mut app = App::new();
    app.tab = Tab::Backups;
    app.handle_key(press(KeyCode::Char('b')));
    assert!(app.pending.is_none());
    assert_eq!(app.level, Level::Error);
    assert_eq!(app.message.as_deref(), Some("No data available."));

    let mut app = App::new();
    app.tab = Tab::Profiles;
    app.handle_key(press(KeyCode::Char('a')));
    assert!(app.pending.is_none());
    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(app.message.as_deref(), Some("No data available."));
}

#[test]
fn a_too_small_terminal_quits_from_an_open_overlay_search_or_info() {
    let mut app = app_with_services();
    app.too_small = true;
    app.overlay = Overlay::Confirm;
    app.pending = Some(Pending::RemoveBackup {
        name: "x".to_string(),
        path: PathBuf::from("/tmp/x.json"),
    });
    app.handle_key(press(KeyCode::Char('q')));
    assert!(app.should_quit);
    assert!(app.pending.is_some());

    let mut app = app_with_services();
    app.too_small = true;
    app.searching = true;
    app.handle_key(press(KeyCode::Esc));
    assert!(!app.should_quit);
    app.handle_key(press(KeyCode::Char('q')));
    assert!(app.should_quit);

    let mut app = app_with_services();
    app.too_small = true;
    app.info = Some(InfoPane {
        title: "Help".to_string(),
        lines: vec!["line".to_string()],
        scroll: 0,
    });
    app.handle_key(press(KeyCode::Char('q')));
    assert!(app.should_quit);
    assert!(app.info.is_some());
}

#[test]
fn a_password_prompt_after_an_async_outcome_closes_an_open_info_pane() {
    let mut app = app_with_services();
    app.running = true;
    app.info = Some(InfoPane {
        title: "Help".to_string(),
        lines: vec!["line".to_string()],
        scroll: 0,
    });
    app.command_tx
        .send(CommandOutcome::JournalNeedsPassword(
            "b.service".to_string(),
        ))
        .expect("send outcome");

    app.poll_command();

    assert!(app.info.is_none());
    assert_eq!(app.overlay, Overlay::Password);
}

#[test]
fn a_unit_file_warning_is_not_reported_as_an_optimal_system() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.services_warning = Some("systemctl exited with an error".to_string());
    }

    let text = app.analysis_lines().join("\n");
    assert!(!text.contains("optimal state"), "{text}");
    assert!(text.contains("Enabled states could not be read"), "{text}");

    app.tab = Tab::Analysis;
    app.handle_key(press(KeyCode::Char('o')));
    assert_eq!(app.overlay, Overlay::None);
    assert!(app.pending.is_none());
    assert!(
        app.message
            .as_deref()
            .unwrap_or_default()
            .contains("Enabled states could not be read")
    );
}

#[test]
fn quick_optimize_reports_a_blame_error_instead_of_nothing_to_optimize() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.blame = Err("blame failed".to_string());
    }
    app.tab = Tab::Analysis;

    app.handle_key(press(KeyCode::Char('o')));

    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(app.message.as_deref(), Some("blame failed"));
}

#[test]
fn reload_is_ignored_while_loading_or_running() {
    let mut app = app_with_services();
    app.loading = true;
    app.handle_key(press(KeyCode::Char('r')));
    assert!(!app.reload_requested);

    app.loading = false;
    app.running = true;
    app.handle_key(press(KeyCode::Char('r')));
    assert!(!app.reload_requested);
    assert_eq!(
        app.message.as_deref(),
        Some("A command is already running.")
    );

    app.running = false;
    app.handle_key(press(KeyCode::Char('r')));
    assert!(app.reload_requested);
    assert!(app.loading);
}

#[test]
fn cancelling_the_password_prompt_clears_the_typed_input() {
    let mut app = app_with_services();
    app.overlay = Overlay::Password;
    app.password_input = "secret".to_string();
    app.pending = Some(Pending::Action(Action::Disable, "b.service".to_string()));

    app.handle_key(press(KeyCode::Esc));

    assert_eq!(app.overlay, Overlay::None);
    assert!(app.pending.is_none());
    assert!(app.password_input.is_empty());
}

#[test]
fn device_units_cannot_open_journal_or_dependencies() {
    let mut app = app_with_services();
    add_device(&mut app);
    app.view = ServiceView::Devices;
    select_service_named(&mut app, "dev-sda.device");

    app.handle_key(press(KeyCode::Char('l')));
    assert!(!app.running);
    assert!(app.info.is_none());
    assert_eq!(
        app.message.as_deref(),
        Some("Device units cannot be managed from here.")
    );

    app.clear_message();
    app.handle_key(press(KeyCode::Char('d')));
    assert!(!app.running);
    assert!(app.info.is_none());
    assert_eq!(
        app.message.as_deref(),
        Some("Device units cannot be managed from here.")
    );
}

#[test]
fn an_invalid_autostart_form_stays_open() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;
    app.handle_key(press(KeyCode::Char('n')));
    assert_eq!(app.overlay, Overlay::Form);

    app.handle_key(press(KeyCode::Enter));

    assert_eq!(app.overlay, Overlay::Form);
    assert_eq!(app.message.as_deref(), Some("A name is required."));
}

#[test]
fn typing_a_delay_above_the_maximum_is_rejected() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;
    app.handle_key(press(KeyCode::Char('d')));

    for key in typed("999") {
        app.handle_key(key);
    }

    assert_eq!(app.delay_input, "99");
}

#[test]
fn unknown_boot_stages_keep_their_own_label() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.boot = Ok(BootSummary {
            total: "18.9s".to_string(),
            detail: "Startup finished in 3.1s (hypervisor) + 12.0s (userspace) = 15.1s".to_string(),
        });
    }

    let text = app.analysis_lines().join("\n");

    assert!(text.contains("hypervisor: 3.1s"), "{text}");
    assert!(!text.contains("comp_hypervisor"), "{text}");
}

#[test]
fn autostart_and_backup_details_scroll_and_reset_with_selection() {
    let mut app = app_with_services();
    app.tab = Tab::Autostart;
    app.autostart_detail_max_scroll.set(4);
    app.handle_key(press(KeyCode::Char('J')));
    app.handle_key(press(KeyCode::Char('J')));
    assert_eq!(app.autostart_detail_scroll, 2);
    app.handle_key(press(KeyCode::PageDown));
    assert_eq!(app.autostart_detail_scroll, 4);
    app.handle_key(press(KeyCode::Down));
    assert_eq!(app.autostart_detail_scroll, 0);

    app.tab = Tab::Backups;
    app.backup_detail_max_scroll.set(3);
    app.handle_key(press(KeyCode::Char('J')));
    assert_eq!(app.backup_detail_scroll, 1);
    app.handle_key(press(KeyCode::PageDown));
    assert_eq!(app.backup_detail_scroll, 3);
    app.handle_key(press(KeyCode::Up));
    assert_eq!(app.backup_detail_scroll, 0);
}

fn mouse_event(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::empty(),
    }
}

#[test]
fn mouse_click_switches_tabs() {
    let mut app = app_with_services();
    app.tab = Tab::Analysis;
    app.layout.set(UiLayout {
        tabs: Rect::new(1, 1, 78, 1),
        ..UiLayout::default()
    });

    app.handle_mouse(mouse_event(MouseEventKind::Down(MouseButton::Left), 50, 1));
    assert_eq!(app.tab, Tab::Backups);

    app.handle_mouse(mouse_event(MouseEventKind::Down(MouseButton::Left), 3, 1));
    assert_eq!(app.tab, Tab::Analysis);
}

#[test]
fn mouse_click_selects_a_row_and_wheel_scrolls_list_and_detail() {
    let mut app = app_with_services();
    app.layout.set(UiLayout {
        tabs: Rect::new(1, 1, 78, 1),
        list: Rect::new(0, 4, 80, 10),
        detail: Rect::new(0, 14, 80, 9),
        ..UiLayout::default()
    });
    app.service_detail_max_scroll.set(10);

    app.handle_mouse(mouse_event(MouseEventKind::Down(MouseButton::Left), 5, 6));
    assert_eq!(app.selected, 0);
    app.handle_mouse(mouse_event(MouseEventKind::Down(MouseButton::Left), 5, 7));
    assert_eq!(app.selected, 1);
    assert_eq!(
        app.selected_service().map(|service| service.name.as_str()),
        Some("a.service")
    );

    app.handle_mouse(mouse_event(MouseEventKind::ScrollUp, 5, 7));
    assert_eq!(app.selected, 0);

    app.handle_mouse(mouse_event(MouseEventKind::ScrollDown, 5, 15));
    assert_eq!(app.service_detail_scroll, 3);
    app.handle_mouse(mouse_event(MouseEventKind::ScrollUp, 5, 15));
    assert_eq!(app.service_detail_scroll, 0);
}

#[test]
fn mouse_wheel_scrolls_an_open_info_pane() {
    let mut app = app_with_services();
    app.info = Some(InfoPane {
        title: "Help".to_string(),
        lines: vec!["line".to_string()],
        scroll: 0,
    });
    app.info_max_scroll.set(10);

    app.handle_mouse(mouse_event(MouseEventKind::ScrollDown, 1, 1));
    assert_eq!(app.info.as_ref().map(|info| info.scroll), Some(3));

    app.handle_mouse(mouse_event(MouseEventKind::ScrollUp, 1, 1));
    assert_eq!(app.info.as_ref().map(|info| info.scroll), Some(0));
}

#[test]
fn clicking_a_tab_leaves_search_mode() {
    let mut app = app_with_services();
    app.searching = true;
    app.query = "a".to_string();
    app.layout.set(UiLayout {
        tabs: Rect::new(1, 1, 78, 1),
        ..UiLayout::default()
    });

    app.handle_mouse(mouse_event(MouseEventKind::Down(MouseButton::Left), 50, 1));

    assert_eq!(app.tab, Tab::Backups);
    assert!(!app.searching);
}

#[test]
fn mouse_click_uses_the_table_offset_and_second_profile_list() {
    let mut app = app_with_services();
    for index in 0..12 {
        add_service_with(
            &mut app,
            &format!("s{index:02}.service"),
            "inactive",
            "dead",
            "disabled",
        );
    }
    app.layout.set(UiLayout {
        tabs: Rect::new(1, 1, 78, 1),
        list: Rect::new(0, 4, 80, 12),
        list_offset: 10,
        ..UiLayout::default()
    });
    app.handle_mouse(mouse_event(MouseEventKind::Down(MouseButton::Left), 5, 6));
    assert_eq!(app.selected, 10);

    add_custom_profile(&mut app, "Mine", &[("cups.service", "disable")]);
    app.tab = Tab::Profiles;
    let builtin = profiles::ids().len() as u16;
    app.profiles_selected = 0;
    app.layout.set(UiLayout {
        tabs: Rect::new(1, 1, 78, 1),
        list: Rect::new(0, 4, 80, 8),
        second_list: Rect::new(0, 12, 80, 6),
        ..UiLayout::default()
    });
    app.handle_mouse(mouse_event(MouseEventKind::Down(MouseButton::Left), 5, 14));
    assert_eq!(app.profiles_selected, builtin as usize);
}

#[test]
fn analysis_wheel_scrolls_and_clicks_are_ignored_while_blocked() {
    let mut app = app_with_services();
    app.tab = Tab::Analysis;
    app.analysis_max_scroll.set(30);
    app.handle_mouse(mouse_event(MouseEventKind::ScrollDown, 5, 10));
    assert_eq!(app.analysis_scroll, 3);

    let mut app = app_with_services();
    app.tab = Tab::Analysis;
    app.overlay = Overlay::Confirm;
    app.layout.set(UiLayout {
        tabs: Rect::new(1, 1, 78, 1),
        ..UiLayout::default()
    });
    app.handle_mouse(mouse_event(MouseEventKind::Down(MouseButton::Left), 50, 1));
    assert_eq!(app.tab, Tab::Analysis);

    let mut app = app_with_services();
    app.too_small = true;
    app.layout.set(UiLayout {
        tabs: Rect::new(1, 1, 78, 1),
        ..UiLayout::default()
    });
    app.handle_mouse(mouse_event(MouseEventKind::Down(MouseButton::Left), 50, 1));
    assert_eq!(app.tab, Tab::Services);
}

#[test]
fn restoring_a_backup_unmasks_and_enables_a_masked_unit() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        if let Ok(services) = &mut data.services {
            let service = services
                .iter_mut()
                .find(|service| service.name == "b.service")
                .expect("b.service");
            service.active = "inactive".to_string();
            service.sub = "dead".to_string();
            service.enabled = "masked".to_string();
        }
        data.backups = Ok(vec![Backup {
            name: "backup".to_string(),
            timestamp: "2026-01-01_00-00-00".to_string(),
            path: PathBuf::from("/tmp/backup.json"),
            services: BTreeMap::from([("b.service".to_string(), "enabled".to_string())]),
        }]);
    }
    app.tab = Tab::Backups;

    app.begin_restore_backup();

    match app.pending.as_ref() {
        Some(Pending::RestoreBackup(plan)) => {
            assert_eq!(plan.unmask, ["b.service"]);
            assert_eq!(plan.enable, ["b.service"]);
            assert_eq!(plan.start, ["b.service"]);
            assert!(plan.disable.is_empty(), "{plan:?}");
            assert!(plan.mask.is_empty(), "{plan:?}");
            assert!(plan.stop.is_empty(), "{plan:?}");
        }
        _ => panic!("expected a restore plan"),
    }
}

#[test]
fn restoring_a_backup_masks_units_that_were_masked_in_the_backup() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.backups = Ok(vec![Backup {
            name: "backup".to_string(),
            timestamp: "2026-01-01_00-00-00".to_string(),
            path: PathBuf::from("/tmp/backup.json"),
            services: BTreeMap::from([("b.service".to_string(), "masked".to_string())]),
        }]);
    }
    app.tab = Tab::Backups;

    app.begin_restore_backup();

    match app.pending.as_ref() {
        Some(Pending::RestoreBackup(plan)) => {
            assert_eq!(plan.disable, ["b.service"]);
            assert_eq!(plan.mask, ["b.service"]);
            assert_eq!(plan.stop, ["b.service"]);
            assert!(plan.unmask.is_empty(), "{plan:?}");
            assert!(plan.enable.is_empty(), "{plan:?}");
            assert!(plan.start.is_empty(), "{plan:?}");
        }
        _ => panic!("expected a restore plan"),
    }
}

#[test]
fn restoring_a_backup_unmasks_a_unit_that_should_be_disabled() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        if let Ok(services) = &mut data.services {
            let service = services
                .iter_mut()
                .find(|service| service.name == "a.service")
                .expect("a.service");
            service.enabled = "masked".to_string();
        }
        data.backups = Ok(vec![Backup {
            name: "backup".to_string(),
            timestamp: "2026-01-01_00-00-00".to_string(),
            path: PathBuf::from("/tmp/backup.json"),
            services: BTreeMap::from([("a.service".to_string(), "disabled".to_string())]),
        }]);
    }
    app.tab = Tab::Backups;

    app.begin_restore_backup();

    match app.pending.as_ref() {
        Some(Pending::RestoreBackup(plan)) => {
            assert_eq!(plan.unmask, ["a.service"]);
            assert_eq!(plan.disable, ["a.service"]);
            assert!(plan.enable.is_empty(), "{plan:?}");
            assert!(plan.stop.is_empty(), "{plan:?}");
        }
        _ => panic!("expected a restore plan"),
    }
}

#[test]
fn restoring_a_backup_permanentizes_enabled_runtime_units() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        if let Ok(services) = &mut data.services {
            let service = services
                .iter_mut()
                .find(|service| service.name == "b.service")
                .expect("b.service");
            service.enabled = "enabled-runtime".to_string();
        }
        data.backups = Ok(vec![Backup {
            name: "backup".to_string(),
            timestamp: "2026-01-01_00-00-00".to_string(),
            path: PathBuf::from("/tmp/backup.json"),
            services: BTreeMap::from([("b.service".to_string(), "enabled".to_string())]),
        }]);
    }
    app.tab = Tab::Backups;

    app.begin_restore_backup();

    match app.pending.as_ref() {
        Some(Pending::RestoreBackup(plan)) => {
            assert_eq!(plan.enable, ["b.service"]);
            assert!(plan.start.is_empty(), "{plan:?}");
            assert!(plan.disable.is_empty(), "{plan:?}");
        }
        _ => panic!("expected a restore plan"),
    }
}

#[test]
fn run_plan_runs_unmask_and_mask_steps_in_order() {
    let plan = profiles::Plan {
        enable: vec!["a.service".to_string()],
        start: vec!["a.service".to_string()],
        disable: vec!["b.service".to_string()],
        stop: vec!["b.service".to_string()],
        unmask: vec!["a.service".to_string()],
        mask: vec!["b.service".to_string()],
    };
    let mut verbs = Vec::new();

    run_plan_with(&plan, "", |verb, _, _| {
        verbs.push(verb.to_string());
        Ok(String::new())
    })
    .expect("plan should run");

    assert_eq!(
        verbs,
        ["unmask", "enable", "start", "disable", "mask", "stop"]
    );
}

#[test]
fn cached_sudo_credentials_result_is_reused_until_it_expires() {
    use std::sync::atomic::Ordering;
    let mut app = app_with_services();
    app.cached_credentials = counting_cached_credentials;
    CACHED_CREDENTIAL_CHECKS.store(0, Ordering::SeqCst);
    app.pending = Some(Pending::Action(Action::Disable, "b.service".to_string()));

    app.run_pending();
    assert_eq!(CACHED_CREDENTIAL_CHECKS.load(Ordering::SeqCst), 1);
    assert_eq!(app.overlay, Overlay::Password);

    app.run_pending();
    assert_eq!(CACHED_CREDENTIAL_CHECKS.load(Ordering::SeqCst), 1);

    app.cached_credentials_at = None;
    app.cached_credentials_ok = false;
    app.running = true;
    app.run_pending();
    assert_eq!(CACHED_CREDENTIAL_CHECKS.load(Ordering::SeqCst), 1);
    assert!(app.pending.is_some());
    assert_eq!(
        app.message.as_deref(),
        Some("A command is already running.")
    );

    app.running = false;
    app.cached_credentials_at =
        Some(Instant::now() - CACHED_CREDENTIALS_TTL - Duration::from_secs(1));
    app.run_pending();
    assert_eq!(CACHED_CREDENTIAL_CHECKS.load(Ordering::SeqCst), 2);
}

fn counting_cached_credentials_true() -> bool {
    CACHED_CREDENTIAL_CHECKS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    true
}

#[test]
fn cached_sudo_credentials_can_skip_the_prompt() {
    let mut app = app_with_services();
    app.cached_credentials = counting_cached_credentials_true;
    CACHED_CREDENTIAL_CHECKS.store(0, std::sync::atomic::Ordering::SeqCst);

    assert!(!app.should_ask_for_password(true));
    assert_eq!(
        CACHED_CREDENTIAL_CHECKS.load(std::sync::atomic::Ordering::SeqCst),
        1
    );
    assert!(!app.should_ask_for_password(true));
    assert_eq!(
        CACHED_CREDENTIAL_CHECKS.load(std::sync::atomic::Ordering::SeqCst),
        1
    );
}

#[test]
fn an_auth_failure_forgets_cached_sudo_credentials() {
    let mut app = app_with_services();
    app.password = Some("secret".to_string());
    app.password_at = Some(Instant::now());
    app.cached_credentials_at = Some(Instant::now());
    app.cached_credentials_ok = true;
    app.running = true;
    app.command_tx
        .send(CommandOutcome::Message(
            Err("Sorry, try again.".to_string()),
        ))
        .expect("send outcome");

    app.poll_command();

    assert!(app.password.is_none());
    assert!(app.password_at.is_none());
    assert!(app.cached_credentials_at.is_none());
    assert!(!app.cached_credentials_ok);
}

#[test]
fn restoring_a_backup_keeps_an_already_masked_unit_masked() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        if let Ok(services) = &mut data.services {
            let service = services
                .iter_mut()
                .find(|service| service.name == "b.service")
                .expect("b.service");
            service.active = "inactive".to_string();
            service.sub = "dead".to_string();
            service.enabled = "masked".to_string();
        }
        data.backups = Ok(vec![Backup {
            name: "backup".to_string(),
            timestamp: "2026-01-01_00-00-00".to_string(),
            path: PathBuf::from("/tmp/backup.json"),
            services: BTreeMap::from([("b.service".to_string(), "masked".to_string())]),
        }]);
    }
    app.tab = Tab::Backups;

    app.begin_restore_backup();

    assert!(app.pending.is_none());
    assert_eq!(
        app.message.as_deref(),
        Some("The system already matches this backup.")
    );
}

#[test]
fn restoring_a_backup_masks_a_disabled_unit_without_disabling_it_again() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.backups = Ok(vec![Backup {
            name: "backup".to_string(),
            timestamp: "2026-01-01_00-00-00".to_string(),
            path: PathBuf::from("/tmp/backup.json"),
            services: BTreeMap::from([("a.service".to_string(), "masked".to_string())]),
        }]);
    }
    app.tab = Tab::Backups;

    app.begin_restore_backup();

    match app.pending.as_ref() {
        Some(Pending::RestoreBackup(plan)) => {
            assert_eq!(plan.mask, ["a.service"]);
            assert!(plan.disable.is_empty(), "{plan:?}");
            assert!(plan.stop.is_empty(), "{plan:?}");
        }
        _ => panic!("expected a restore plan"),
    }
}

#[test]
fn restoring_a_backup_unmasks_and_disables_a_masked_active_unit() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        if let Ok(services) = &mut data.services {
            let service = services
                .iter_mut()
                .find(|service| service.name == "b.service")
                .expect("b.service");
            service.enabled = "masked".to_string();
        }
        data.backups = Ok(vec![Backup {
            name: "backup".to_string(),
            timestamp: "2026-01-01_00-00-00".to_string(),
            path: PathBuf::from("/tmp/backup.json"),
            services: BTreeMap::from([("b.service".to_string(), "disabled".to_string())]),
        }]);
    }
    app.tab = Tab::Backups;

    app.begin_restore_backup();

    match app.pending.as_ref() {
        Some(Pending::RestoreBackup(plan)) => {
            assert_eq!(plan.unmask, ["b.service"]);
            assert_eq!(plan.disable, ["b.service"]);
            assert_eq!(plan.stop, ["b.service"]);
            assert!(plan.enable.is_empty(), "{plan:?}");
        }
        _ => panic!("expected a restore plan"),
    }
}

#[test]
fn restoring_a_backup_does_not_start_an_active_unmasked_unit() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        if let Ok(services) = &mut data.services {
            let service = services
                .iter_mut()
                .find(|service| service.name == "b.service")
                .expect("b.service");
            service.enabled = "masked".to_string();
        }
        data.backups = Ok(vec![Backup {
            name: "backup".to_string(),
            timestamp: "2026-01-01_00-00-00".to_string(),
            path: PathBuf::from("/tmp/backup.json"),
            services: BTreeMap::from([("b.service".to_string(), "enabled".to_string())]),
        }]);
    }
    app.tab = Tab::Backups;

    app.begin_restore_backup();

    match app.pending.as_ref() {
        Some(Pending::RestoreBackup(plan)) => {
            assert_eq!(plan.unmask, ["b.service"]);
            assert_eq!(plan.enable, ["b.service"]);
            assert!(plan.start.is_empty(), "{plan:?}");
        }
        _ => panic!("expected a restore plan"),
    }
}

#[test]
fn restoring_a_backup_ignores_generated_alias_transient_and_bad_targets() {
    let mut app = app_with_services();
    if let Some(data) = app.data.as_mut() {
        data.backups = Ok(vec![Backup {
            name: "backup".to_string(),
            timestamp: "2026-01-01_00-00-00".to_string(),
            path: PathBuf::from("/tmp/backup.json"),
            services: BTreeMap::from([
                ("a.service".to_string(), "generated".to_string()),
                ("b.service".to_string(), "alias".to_string()),
            ]),
        }]);
    }
    app.tab = Tab::Backups;

    app.begin_restore_backup();

    assert!(app.pending.is_none());
    assert_eq!(
        app.message.as_deref(),
        Some("The system already matches this backup.")
    );
}
