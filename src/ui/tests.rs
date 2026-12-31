use super::*;
use crate::app::InfoPane;
use crate::custom_profiles::CustomProfile;
use crate::service_db::ServiceEntry;
use crate::system::{BlameEntry, BootSummary, Service, SystemData, SystemInfo};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ratatui::text::Line;

fn sample_data() -> SystemData {
    SystemData {
        info: SystemInfo {
            os: "Pardus".to_string(),
            kernel: "6.1.0".to_string(),
            ram: "8.0 GB".to_string(),
            uptime: "1h 2m".to_string(),
        },
        boot: Ok(BootSummary {
            total: "22.713s".to_string(),
            detail: "Startup finished in 22.713s".to_string(),
        }),
        blame: Ok(vec![BlameEntry {
            time: "2.345s".to_string(),
            name: "NetworkManager-wait-online.service".to_string(),
        }]),
        services: Ok(vec![Service {
            name: "NetworkManager.service".to_string(),
            active: "active".to_string(),
            sub: "running".to_string(),
            description: "Network Manager".to_string(),
            enabled: "enabled".to_string(),
        }]),
        services_warning: None,
        autostart: Ok(vec![AutostartEntry {
            path: std::path::PathBuf::from("/home/user/.config/autostart/example.desktop"),
            name: "Example App".to_string(),
            exec: "example --start".to_string(),
            comment: String::new(),
            icon: "system-run".to_string(),
            delay: 5,
            enabled: false,
        }]),
        backups: Ok(Vec::new()),
        custom_profiles: Ok(Vec::new()),
    }
}

fn loaded_app(tab: Tab) -> App {
    let mut app = App::new();
    app.tab = tab;
    app.loading = false;
    app.data = Some(sample_data());
    app.service_type_filter = crate::filters::ServiceTypeFilter::All;
    app
}

fn render_to_string(app: &App, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|frame| render(frame, app)).expect("draw");
    terminal.backend().to_string()
}

fn render_service_detail_to_string(lines: &[Line], width: u16, height: u16, scroll: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| {
            let area = frame.area();
            render_service_detail(frame, lines, area, scroll);
        })
        .expect("draw");
    terminal.backend().to_string()
}

#[test]
fn analysis_tab_shows_system_and_boot_data() {
    let app = loaded_app(Tab::Analysis);
    let text = render_to_string(&app, 90, 24);
    assert!(text.contains("Analysis"));
    assert!(text.contains("Pardus"));
    assert!(text.contains("22.713s"));
    assert!(text.contains("NetworkManager-wait-online.service"));
}

#[test]
fn services_tab_shows_the_table_and_details() {
    let app = loaded_app(Tab::Services);
    let text = render_to_string(&app, 100, 24);
    assert!(text.contains("Service"));
    assert!(text.contains("NetworkManager.service"));
    assert!(text.contains("Critical"));
}

#[test]
fn loading_state_is_shown_before_data_arrives() {
    let app = App::new();
    let text = render_to_string(&app, 90, 24);
    assert!(text.contains("Loading..."));
}

#[test]
fn service_state_labels_fit_the_enabled_column() {
    for state in [
        "enabled",
        "disabled",
        "static",
        "indirect",
        "generated",
        "masked",
        "masked-runtime",
        "failed",
    ] {
        let label = state_label(state);
        assert!(
            label.chars().count() <= 10,
            "state label {label:?} for {state} is wider than the Enabled column"
        );
    }
}

#[test]
fn unknown_state_values_are_left_alone() {
    assert_eq!(state_label("something-new"), "something-new");
}

#[test]
fn turkish_state_labels_fit_the_state_columns() {
    for state in [
        "active",
        "inactive",
        "failed",
        "masked",
        "masked-runtime",
        "enabled",
        "enabled-runtime",
        "disabled",
        "static",
        "indirect",
        "generated",
        "running",
        "exited",
        "dead",
        "plugged",
        "mounted",
        "linked",
        "waiting",
        "listening",
        "activating",
        "deactivating",
        "reloading",
        "auto-restart",
        "unknown",
        "alias",
        "transient",
        "bad",
        "start",
        "stop",
        "mounting",
        "unmounting",
        "maintenance",
    ] {
        let key = state_key(state).unwrap_or_else(|| panic!("no key for state {state}"));
        let label = i18n::translation(Lang::Tr, key);
        assert!(
            label.chars().count() <= 10,
            "Turkish state label {label:?} for {state} is wider than 10 columns"
        );
    }
}

#[test]
fn turkish_table_headers_fit_their_columns() {
    let delay = i18n::translation(Lang::Tr, "delay");
    assert!(
        delay.chars().count() <= AUTOSTART_DELAY_WIDTH as usize,
        "Gecikme does not fit in {AUTOSTART_DELAY_WIDTH} columns"
    );

    let enable = i18n::translation(Lang::Tr, "tui_enable_count");
    assert!(
        enable.chars().count() <= PROFILE_COUNT_WIDTH as usize,
        "Etkinleştir does not fit in {PROFILE_COUNT_WIDTH} columns"
    );

    let disable = i18n::translation(Lang::Tr, "tui_disable_count");
    assert!(
        disable.chars().count() <= PROFILE_DISABLE_WIDTH as usize,
        "Kapat does not fit in {PROFILE_DISABLE_WIDTH} columns"
    );
}

#[test]
fn turkish_filter_bar_fits_the_minimum_width() {
    let tr = |key| i18n::translation(Lang::Tr, key);
    let statuses = [
        "filter_all",
        "filter_active",
        "filter_inactive",
        "filter_disabled",
        "filter_masked",
    ];
    let types = [
        "type_all",
        "type_suggestion",
        "type_critical",
        "type_required",
    ];
    let sorts = ["tui_sort_name", "tui_sort_time"];
    let mut widest = 0;

    for status in statuses {
        for kind in types {
            for sort in sorts {
                let line = format!(
                    "f: {}={}   t: {}={}   s: {}={}   / {}",
                    tr("tui_status"),
                    tr(status),
                    tr("tui_type_filter"),
                    tr(kind),
                    tr("tui_sort"),
                    tr(sort),
                    tr("tui_search"),
                );
                widest = widest.max(line.chars().count());
            }
        }
    }

    assert!(
        widest <= MIN_WIDTH as usize,
        "widest Turkish filter line is {widest} columns, terminal minimum is {MIN_WIDTH}"
    );
}

#[test]
fn action_menu_overlay_lists_the_available_actions() {
    let mut app = loaded_app(Tab::Services);
    app.overlay = Overlay::Menu;
    let text = render_to_string(&app, 100, 24);
    assert!(text.contains("Disable"));
    assert!(text.contains("Stop"));
    assert!(text.contains("Disable and Stop"));
    assert!(text.contains("Mask"));
    assert!(!text.contains("Unmask"));
}

#[test]
fn static_unit_menu_offers_mask_not_disable() {
    let mut app = loaded_app(Tab::Services);
    if let Some(data) = app.data.as_mut()
        && let Ok(services) = &mut data.services
    {
        services[0].enabled = "static".to_string();
    }
    app.overlay = Overlay::Menu;
    let text = render_to_string(&app, 100, 24);
    assert!(text.contains("Mask"));
    assert!(text.contains("Stop"));
    assert!(!text.contains("Disable"));
    assert!(!text.contains("Unmask"));
}

#[test]
fn info_pane_shows_its_title_and_content() {
    let mut app = loaded_app(Tab::Services);
    app.info = Some(crate::app::InfoPane {
        title: "Log: sshd.service".to_string(),
        lines: vec!["Oct 16 host systemd[1]: Started sshd.".to_string()],
        scroll: 0,
    });

    let text = render_to_string(&app, 100, 24);
    assert!(text.contains("Log: sshd.service"));
    assert!(text.contains("Started sshd."));
}

#[test]
fn autostart_tab_lists_entries() {
    let app = loaded_app(Tab::Autostart);
    let text = render_to_string(&app, 100, 24);
    assert!(text.contains("Example App"));
    assert!(text.contains("disabled"));
    assert!(text.contains("example --start"));
}

#[test]
fn add_form_overlay_shows_both_fields() {
    let mut app = loaded_app(Tab::Autostart);
    app.overlay = Overlay::Form;
    app.form_values = vec!["My App".to_string(), "myapp".to_string()];

    let text = render_to_string(&app, 100, 24);
    assert!(text.contains("New Autostart Entry"));
    assert!(text.contains("My App"));
}

#[test]
fn profiles_tab_lists_profiles_and_their_plan() {
    let app = loaded_app(Tab::Profiles);
    let text = render_to_string(&app, 120, 24);
    assert!(text.contains("Minimum Services"));
    assert!(text.contains("Estimated Savings"));
    assert!(text.contains("✘"));
}

#[test]
fn backups_tab_lists_restore_points() {
    let mut app = loaded_app(Tab::Backups);
    if let Some(data) = app.data.as_mut() {
        data.backups = Ok(vec![crate::backups::Backup {
            name: "backup-1".to_string(),
            timestamp: "2026-01-01 10:00".to_string(),
            path: std::path::PathBuf::from("/tmp/backup-1.json"),
            services: std::collections::BTreeMap::from([(
                "cups.service".to_string(),
                "disabled".to_string(),
            )]),
        }]);
    }

    let text = render_to_string(&app, 120, 24);
    assert!(text.contains("Restore Points"));
    assert!(text.contains("backup-1"));
    assert!(text.contains("2026-01-01 10:00"));
}

#[test]
fn profiles_layout_shows_full_profile_names_at_eighty_columns() {
    let app = loaded_app(Tab::Profiles);
    let text = render_to_string(&app, 80, 24);
    assert!(text.contains("Minimum Services"), "{text}");
    assert!(text.contains("Developer Mode"), "{text}");
    assert!(text.contains("Office Mode"), "{text}");
}

#[test]
fn backups_stacked_layout_shows_full_names_at_eighty_columns() {
    let mut app = loaded_app(Tab::Backups);
    let name = "Restore Point (19.12.2026 00:44:07)";
    if let Some(data) = app.data.as_mut() {
        data.backups = Ok(vec![crate::backups::Backup {
            name: name.to_string(),
            timestamp: "2026-12-19_00-44-07".to_string(),
            path: std::path::PathBuf::from("/tmp/backup.json"),
            services: std::collections::BTreeMap::from([(
                "cups.service".to_string(),
                "disabled".to_string(),
            )]),
        }]);
    }

    let text = render_to_string(&app, 80, 24);
    assert!(text.contains(name), "{text}");
    assert!(text.contains("Details"), "{text}");
}

#[test]
fn services_table_fits_eighty_columns_without_clipping_headers() {
    let mut app = loaded_app(Tab::Services);
    if let Some(data) = app.data.as_mut() {
        data.blame = Ok(vec![BlameEntry {
            time: "1min 50.857s".to_string(),
            name: "NetworkManager.service".to_string(),
        }]);
    }

    let text = render_to_string(&app, 80, 24);
    let header = text
        .lines()
        .find(|line| line.contains("Service") && line.contains("State"))
        .expect("services header");
    assert!(header.contains("Sub State"), "{header}");
    assert!(!header.contains("Type"), "{header}");
    assert!(text.contains("NetworkManager.service"), "{text}");
    assert!(text.contains("1min 50.857s"), "{text}");

    let wide = render_to_string(&app, 100, 24);
    let wide_header = wide
        .lines()
        .find(|line| line.contains("Service") && line.contains("State"))
        .expect("wide services header");
    assert!(wide_header.contains("Type"), "{wide_header}");
}

#[test]
fn services_title_shows_the_unit_type_and_count() {
    let app = loaded_app(Tab::Services);
    let text = render_to_string(&app, 100, 24);
    assert!(text.contains("Services (.service)"));
    assert!(text.contains("1/1 services"));
}

#[test]
fn action_bar_shows_the_keys_for_the_active_tab() {
    let analysis = render_to_string(&loaded_app(Tab::Analysis), 120, 24);
    assert!(analysis.contains("o: optimize"));
    assert!(analysis.contains("w: report"));

    let services = render_to_string(&loaded_app(Tab::Services), 120, 24);
    assert!(services.contains("Enter/a: actions"));
    assert!(services.contains("v: unit type"));
    assert!(services.contains("J/K: scroll"));

    let autostart = render_to_string(&loaded_app(Tab::Autostart), 120, 24);
    assert!(autostart.contains("space: enable/disable"));

    let profiles = render_to_string(&loaded_app(Tab::Profiles), 120, 24);
    assert!(profiles.contains("n: new"));
    assert!(profiles.contains("b: restore point"));

    let backups = render_to_string(&loaded_app(Tab::Backups), 120, 24);
    assert!(backups.contains("d: restore"));
}

#[test]
fn the_action_bar_fits_a_normal_terminal() {
    for tab in [
        Tab::Analysis,
        Tab::Services,
        Tab::Autostart,
        Tab::Profiles,
        Tab::Backups,
    ] {
        let hints = action_hints(&loaded_app(tab));
        assert!(hints.chars().count() <= 80, "{tab:?}: {hints}");
    }
}

#[test]
fn the_status_line_advertises_the_language_key() {
    let text = render_to_string(&loaded_app(Tab::Analysis), 120, 24);
    assert!(text.contains("L: language"));
}

fn render_buffer(app: &App, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|frame| render(frame, app)).expect("draw");
    terminal.backend().buffer().clone()
}

#[test]
fn the_theme_paints_titles_states_and_the_selection() {
    let mut app = loaded_app(Tab::Services);
    if let Some(data) = app.data.as_mut()
        && let Ok(services) = &mut data.services
    {
        services.push(Service {
            name: "cups.service".to_string(),
            active: "failed".to_string(),
            sub: "failed".to_string(),
            description: "Printing".to_string(),
            enabled: "disabled".to_string(),
        });
    }

    let buffer = render_buffer(&app, 100, 30);
    let colours: Vec<Color> = buffer.content.iter().map(|cell| cell.fg).collect();

    assert!(colours.contains(&ACCENT), "no accent colour");
    assert!(colours.contains(&OK), "no healthy colour");
    assert!(colours.contains(&BAD), "no failure colour");
    assert!(colours.contains(&MUTED), "no muted colour");
    assert!(
        buffer
            .content
            .iter()
            .any(|cell| cell.modifier.contains(Modifier::REVERSED)),
        "the selected row is not highlighted"
    );
}

#[test]
fn the_status_line_reports_success_and_failure_in_colour() {
    let mut app = loaded_app(Tab::Services);
    app.message = Some("Disable failed.".to_string());
    app.level = Level::Error;
    let buffer = render_buffer(&app, 100, 30);
    assert!(buffer.content.iter().any(|cell| cell.fg == BAD));

    app.level = Level::Success;
    let buffer = render_buffer(&app, 100, 30);
    assert!(buffer.content.iter().any(|cell| cell.fg == OK));
}

#[test]
fn tiny_terminals_do_not_panic() {
    let mut confirming = loaded_app(Tab::Services);
    confirming.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    confirming.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    for (width, height) in [(20, 6), (10, 4), (1, 1)] {
        let _ = render_to_string(&loaded_app(Tab::Services), width, height);
        let _ = render_to_string(&confirming, width, height);
    }
}

#[test]
fn fits_asks_for_both_dimensions() {
    assert!(fits(80, 24));
    assert!(fits(200, 60));
    assert!(!fits(79, 24));
    assert!(!fits(80, 23));
}

#[test]
fn a_terminal_below_the_minimum_shows_only_the_notice() {
    let app = loaded_app(Tab::Services);

    let text = render_to_string(&app, 79, 23);

    assert!(text.contains("Terminal too small"), "{text}");
    assert!(text.contains("Size: 79x23"), "{text}");
    assert!(text.contains("80x24 needed"), "{text}");
    assert!(text.contains("press q to quit"), "{text}");
    assert!(!text.contains("NetworkManager.service"), "{text}");
    assert!(!text.contains("Analysis"), "{text}");
}

#[test]
fn the_smallest_supported_terminal_draws_the_interface() {
    let app = loaded_app(Tab::Services);

    let text = render_to_string(&app, MIN_WIDTH, MIN_HEIGHT);

    assert!(!text.contains("Terminal too small"), "{text}");
    assert!(text.contains("NetworkManager.service"), "{text}");
}

#[test]
fn the_confirmation_dialog_counts_wrapped_rows() {
    assert_eq!(wrapped_rows("short question?", 40), 1);
    assert_eq!(wrapped_rows("a question that does not fit", 10), 3);
    assert_eq!(wrapped_rows("unbreakablesupercalifragilistic", 5), 7);
    assert_eq!(wrapped_rows("anything", 0), 1);
    assert_eq!(wrapped_rows("ab    cd", 8), 1);
    assert_eq!(wrapped_rows("ab    cd", 7), 2);
}

#[test]
fn password_dialog_keeps_the_key_hint_visible() {
    let mut app = loaded_app(Tab::Services);
    app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));

    let text = render_to_string(&app, 80, 24);
    assert!(text.contains("Enter to run"), "{text}");
    assert!(text.contains("Esc to cancel"), "{text}");
}

#[test]
fn the_language_menu_lists_every_language() {
    let mut app = loaded_app(Tab::Analysis);
    app.handle_key(KeyEvent::new(KeyCode::Char('L'), KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));

    let text = render_to_string(&app, 80, 24);
    assert!(text.contains("Language"), "{text}");
    assert!(text.contains("English"), "{text}");
    assert!(text.contains("Türkçe"), "{text}");
    assert!(text.contains("Up/Down: choose"), "{text}");
}

#[test]
fn the_delay_dialog_shows_the_value_and_the_key_hint() {
    let mut app = loaded_app(Tab::Autostart);
    app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));

    let text = render_to_string(&app, 80, 24);
    assert!(text.contains("Delay in seconds:"), "{text}");
    assert!(text.contains("5s"), "{text}");
    assert!(
        text.contains("↑/↓: 1s    Enter: save    Esc: cancel"),
        "{text}"
    );
}

#[test]
fn confirmation_dialog_keeps_the_key_hint_visible() {
    let mut app = loaded_app(Tab::Services);
    if let Some(data) = app.data.as_mut() {
        data.services = Ok(vec![Service {
            name: "systemd-networkd-wait-online.service".to_string(),
            active: "active".to_string(),
            sub: "running".to_string(),
            description: "Wait for the network to come online".to_string(),
            enabled: "enabled".to_string(),
        }]);
    }
    app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    let text = render_to_string(&app, 80, 24);
    assert!(
        text.contains("Disable systemd-networkd-wait-online"),
        "{text}"
    );
    assert!(text.contains("Enter to confirm"), "{text}");
    assert!(text.contains("Esc to cancel"), "{text}");
}

#[test]
fn a_long_service_description_is_not_clipped() {
    const DESCRIPTION: &str = "This mock service exists only to exercise the detail pane. \
        Its deliberately long description keeps wrapping across several rows until it reaches \
        the final marker END-OF-DESCRIPTION.";
    const SUGGESTION: &str = "This mock suggestion is equally long so the second wrapped \
        paragraph also has to fit inside the pane without clipping and ends with \
        END-OF-SUGGESTION.";

    let service = Service {
        name: "mock-long-description.service".to_string(),
        active: "active".to_string(),
        sub: "running".to_string(),
        description: String::new(),
        enabled: "enabled".to_string(),
    };
    let entry = ServiceEntry {
        description_tr: DESCRIPTION.to_string(),
        description_en: DESCRIPTION.to_string(),
        suggestion_tr: SUGGESTION.to_string(),
        suggestion_en: SUGGESTION.to_string(),
        critical: false,
        required: false,
    };

    let lines = service_detail_lines_with(Some(&service), Some(&entry), "");
    let height = service_detail_height(26);

    assert_eq!(height, SERVICE_DETAIL_HEIGHT);
    assert!(
        height >= block_height(&lines, MIN_WIDTH),
        "the fixed detail pane is shorter than the mock description"
    );

    let text = render_service_detail_to_string(&lines, MIN_WIDTH, height, 0);

    assert!(text.contains("END-OF-DESCRIPTION."), "{text}");
    assert!(text.contains("END-OF-SUGGESTION."), "{text}");
}

#[test]
fn a_detail_taller_than_the_pane_scrolls_to_its_end() {
    let long = format!(
        "{}END-OF-SCROLL",
        "This sentence is long enough to wrap across several rows of the detail pane and \
         keeps going so the content is taller than the fixed nine-row pane "
            .repeat(4)
    );
    let service = Service {
        name: "mock-scrollable.service".to_string(),
        active: "active".to_string(),
        sub: "running".to_string(),
        description: String::new(),
        enabled: "enabled".to_string(),
    };
    let entry = ServiceEntry {
        description_tr: long.clone(),
        description_en: long.clone(),
        suggestion_tr: String::new(),
        suggestion_en: String::new(),
        critical: false,
        required: false,
    };

    let lines = service_detail_lines_with(Some(&service), Some(&entry), "");
    let width = MIN_WIDTH;
    let height = SERVICE_DETAIL_HEIGHT;
    let (total_rows, visible_rows) = detail_metrics(&lines, Rect::new(0, 0, width, height));
    let max_scroll = total_rows - visible_rows;
    assert!(max_scroll > 0, "the fixture must overflow the pane");

    let top = render_service_detail_to_string(&lines, width, height, 0);
    let bottom = render_service_detail_to_string(&lines, width, height, max_scroll);

    assert!(
        top.contains(&format!("Details 1-{visible_rows}/{total_rows}")),
        "{top}"
    );
    assert!(!top.contains("END-OF-SCROLL"), "{top}");
    assert!(
        bottom.contains(&format!(
            "Details {}-{total_rows}/{total_rows}",
            max_scroll + 1
        )),
        "{bottom}"
    );
    assert!(bottom.contains("END-OF-SCROLL"), "{bottom}");
}

#[test]
fn services_detail_pane_keeps_its_height_across_selection() {
    let mut app = loaded_app(Tab::Services);
    if let Some(data) = app.data.as_mut()
        && let Ok(services) = &mut data.services
    {
        services.push(Service {
            name: "zzz.service".to_string(),
            active: "inactive".to_string(),
            sub: "dead".to_string(),
            description: String::new(),
            enabled: "disabled".to_string(),
        });
    }

    let details_row = |app: &mut App, selected: usize| {
        app.selected = selected;
        let text = render_to_string(app, 80, 24);
        text.lines()
            .position(|line| line.contains("Details"))
            .expect("details pane title")
    };

    let first = details_row(&mut app, 0);
    let second = details_row(&mut app, 1);
    assert_eq!(first, second);
}

#[test]
fn a_wrapping_autostart_path_is_not_clipped() {
    let mut app = loaded_app(Tab::Autostart);
    let long_path = format!("/home/user/.config/autostart/{}.desktop", "a".repeat(60));
    if let Some(data) = app.data.as_mut()
        && let Ok(entries) = &mut data.autostart
    {
        entries[0].path = std::path::PathBuf::from(&long_path);
    }

    let text = render_to_string(&app, MIN_WIDTH, MIN_HEIGHT);

    assert!(text.contains("Command: example --start"), "{text}");
    assert!(text.contains("File:"), "{text}");
    assert!(text.contains("/home/user/.config/autostart/"), "{text}");
    assert!(text.contains(".desktop"), "{text}");
}

fn with_custom_profile(tab: Tab) -> App {
    let mut app = loaded_app(tab);
    if let Some(data) = app.data.as_mut() {
        data.custom_profiles = Ok(vec![CustomProfile {
            name: "My Profile".to_string(),
            services: std::collections::BTreeMap::from([
                ("cups.service".to_string(), "disable".to_string()),
                ("bluetooth.service".to_string(), "disable".to_string()),
            ]),
            path: std::path::PathBuf::from("/home/user/.config/bootfn-tui/profiles/myprofile.json"),
        }]);
    }
    app
}

#[test]
fn the_profiles_tab_lists_the_users_own_profiles() {
    let mut app = with_custom_profile(Tab::Profiles);
    app.profiles_selected = crate::profiles::ids().len();

    let text = render_to_string(&app, 100, 24);

    assert!(text.contains("User Custom Profiles"), "{text}");
    assert!(text.contains("> My Profile"), "{text}");
    assert!(text.contains("Minimum Services"), "{text}");
    assert!(text.contains("2 service rules"), "{text}");
    assert!(text.contains("Printer Service (CUPS)"), "{text}");
}

#[test]
fn a_long_profile_detail_scrolls_to_its_last_rule() {
    let mut app = loaded_app(Tab::Profiles);

    let top = render_to_string(&app, 80, 24);
    let max_scroll = app.profile_detail_max_scroll.get();
    assert!(max_scroll > 0, "{top}");
    assert!(top.contains("Details 1-17/"), "{top}");
    assert!(!top.contains("Wait for Network Online"), "{top}");

    app.profile_detail_scroll = max_scroll;
    let bottom = render_to_string(&app, 80, 24);
    assert!(bottom.contains("Wait for Network Online"), "{bottom}");
}

#[test]
fn an_empty_custom_list_says_so() {
    let text = render_to_string(&loaded_app(Tab::Profiles), 100, 24);
    assert!(text.contains("No custom profiles found."), "{text}");
}

#[test]
fn the_new_profile_form_shows_every_candidate_and_its_hint() {
    let mut app = loaded_app(Tab::Profiles);
    app.overlay = Overlay::ProfileForm;
    app.profile_name = "Work".to_string();
    app.profile_form_index = 1;
    app.profile_form_rules[0] = custom_profiles::RuleChoice::Enable;
    app.profile_form_rules[2] = custom_profiles::RuleChoice::Disable;

    let text = render_to_string(&app, 90, 30);

    assert!(text.contains("Create New Custom Profile"), "{text}");
    assert!(text.contains("Profile Name: Work"), "{text}");
    assert!(text.contains("> [+] Printer Service (CUPS)"), "{text}");
    assert!(text.contains("[-] Bluetooth Support"), "{text}");
    assert!(text.contains("[ ] Cellular Modem Controller"), "{text}");
    assert!(text.contains("Enter: create"), "{text}");
}

#[test]
fn list_errors_are_shown_instead_of_the_empty_state() {
    let mut app = loaded_app(Tab::Autostart);
    if let Some(data) = app.data.as_mut() {
        data.autostart = Err("autostart read failed".to_string());
    }
    let text = render_to_string(&app, 100, 24);
    assert!(text.contains("autostart read failed"), "{text}");
    assert!(!text.contains("No startup application found"), "{text}");

    let mut app = loaded_app(Tab::Backups);
    if let Some(data) = app.data.as_mut() {
        data.backups = Err("backups read failed".to_string());
    }
    let text = render_to_string(&app, 100, 24);
    assert!(text.contains("backups read failed"), "{text}");
    assert!(!text.contains("Press 'b' to create one"), "{text}");

    let mut app = loaded_app(Tab::Profiles);
    if let Some(data) = app.data.as_mut() {
        data.custom_profiles = Err("profiles read failed".to_string());
    }
    let text = render_to_string(&app, 100, 24);
    assert!(text.contains("profiles read failed"), "{text}");
    assert!(!text.contains("No custom profiles found"), "{text}");
}

#[test]
fn a_service_without_a_kb_entry_shows_its_systemd_description() {
    let service = Service {
        name: "unknown.service".to_string(),
        active: "inactive".to_string(),
        sub: "dead".to_string(),
        description: "Some systemd description".to_string(),
        enabled: "disabled".to_string(),
    };

    let lines = service_detail_lines_with(Some(&service), None, "");
    let text: Vec<String> = lines
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect();

    assert!(
        text.iter().any(|line| line == "Some systemd description"),
        "{text:?}"
    );
    assert!(
        text.iter()
            .any(|line| line.contains("No knowledge-base entry")),
        "{text:?}"
    );
}

#[test]
fn analysis_and_info_scroll_limits_account_for_the_visible_rows() {
    let mut app = loaded_app(Tab::Analysis);
    if let Some(data) = app.data.as_mut() {
        data.blame = Ok((0..30)
            .map(|index| BlameEntry {
                time: format!("{}s", index + 1),
                name: format!("service-{index}.service"),
            })
            .collect());
    }
    let text = render_to_string(&app, 80, 24);
    let total_lines = app.analysis_lines().len() as u16;
    assert!(total_lines > 24, "{text}");
    let max_scroll = app.analysis_max_scroll.get();
    assert!(max_scroll > 0, "{text}");
    assert!(
        max_scroll < total_lines - 1,
        "max={max_scroll} lines={total_lines}"
    );

    let mut app = loaded_app(Tab::Analysis);
    app.info = Some(InfoPane {
        title: "Log".to_string(),
        lines: (0..30).map(|index| index.to_string()).collect(),
        scroll: 0,
    });
    let _ = render_to_string(&app, 80, 24);
    assert_eq!(app.info_max_scroll.get(), 10);
}

#[test]
fn a_long_status_message_wraps_onto_several_rows() {
    let mut app = loaded_app(Tab::Analysis);
    app.message = Some(format!("{}TAIL-MARKER", "x".repeat(120)));
    app.level = Level::Error;

    let text = render_to_string(&app, 80, 24);

    assert!(text.contains("TAIL-MARKER"), "{text}");
}

#[test]
fn a_suggestion_line_with_a_colon_keeps_its_style() {
    let line = analysis_line("      Note: this suggestion stays muted");
    assert_eq!(line.style, Style::new().fg(MUTED));
}

#[test]
fn short_duration_rows_keep_the_time_style() {
    let slowest = analysis_line("      2.345s  b.service");
    assert_eq!(slowest.spans[1].style, time_style("2.345s"));
    assert_eq!(slowest.spans[1].content, "2.345s  ");
    assert_eq!(slowest.spans[2].content, "b.service");

    let optimizable = analysis_line("        1.500s  cups.service");
    assert_eq!(optimizable.spans[1].style, time_style("1.500s"));
    assert_eq!(optimizable.spans[1].content, "1.500s  ");
}

#[test]
fn search_matches_are_highlighted_and_counted() {
    assert_eq!(match_ranges("NetworkManager.service", "net"), vec![(0, 3)]);
    assert_eq!(
        match_ranges("a.b.service.d.service", "service"),
        vec![(4, 11), (14, 21)]
    );
    assert_eq!(match_ranges("Örnek Servis", "servis"), vec![(7, 13)]);
    assert!(match_ranges("abc", "").is_empty());

    let spans = highlight_spans("NetworkManager", "net", Style::new());
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].content, "Net");
    assert_eq!(spans[0].style, Style::new().fg(ACCENT).bold());
    assert_eq!(spans[1].content, "workManager");
    assert_eq!(spans[1].style, Style::new());

    let mut app = loaded_app(Tab::Services);
    app.query = "network".to_string();
    let text = render_to_string(&app, 80, 24);
    assert!(text.contains("/network"), "{text}");
    assert!(text.contains("1 result"), "{text}");
    assert!(!text.contains("1 results"), "{text}");

    app.query = "zzz".to_string();
    let text = render_to_string(&app, 80, 24);
    assert!(text.contains("/zzz"), "{text}");
    assert!(text.contains("0 results"), "{text}");
}

#[test]
fn the_action_menu_shows_the_selected_unit_state_and_locked_hint() {
    let mut app = loaded_app(Tab::Services);
    app.overlay = Overlay::Menu;
    let text = render_to_string(&app, 100, 24);
    assert!(text.contains("Active · running · enabled"), "{text}");
    assert!(!text.contains("Boot actions are locked"), "{text}");

    if let Some(data) = app.data.as_mut() {
        data.services = Ok(vec![Service {
            name: "static.service".to_string(),
            active: "inactive".to_string(),
            sub: "dead".to_string(),
            description: String::new(),
            enabled: "static".to_string(),
        }]);
    }
    let text = render_to_string(&app, 100, 24);
    assert!(text.contains("Inactive · dead · static"), "{text}");
    assert!(
        text.contains("Boot actions are locked for this unit."),
        "{text}"
    );
}

#[test]
fn render_records_the_clickable_layout() {
    let services = loaded_app(Tab::Services);
    let _ = render_to_string(&services, 80, 24);
    let layout = services.layout.get();
    assert_eq!(layout.tabs, Rect::new(1, 1, 78, 1));
    assert!(layout.list.height > 0);
    assert_eq!(layout.detail.height, SERVICE_DETAIL_HEIGHT);
    assert!(layout.list.y + layout.list.height <= layout.detail.y);

    let profiles = loaded_app(Tab::Profiles);
    let _ = render_to_string(&profiles, 80, 24);
    let layout = profiles.layout.get();
    assert!(layout.list.height > 0);
    assert!(layout.second_list.height > 0);

    let backups = loaded_app(Tab::Backups);
    let _ = render_to_string(&backups, 80, 24);
    let layout = backups.layout.get();
    assert!(layout.list.height > 0);
    assert!(layout.detail.height > 0);
}
