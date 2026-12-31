use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Cell, Clear, List, ListState, Paragraph, Row, Table, TableState, Tabs, Wrap,
};

use crate::app::{App, Level, Overlay, Tab, UiLayout, is_locked_enabled_state};
use crate::autostart::AutostartEntry;
use crate::custom_profiles::{self, CustomProfile};
use crate::i18n;
use crate::i18n::Lang;
use crate::system::{self, Service};
use crate::{profiles, service_db};

// Only the sixteen named terminal colours are used, never RGB: the interface
// then follows whatever palette the user's terminal is themed with instead of
// looking right on exactly one background. Colour is always a second signal,
// never the only one - every state is also spelled out in words.

// Below this the interface cannot be read any more: the filter line alone needs
// about 72 columns, and the tab bar, the table and its detail pane need the
// rows. A smaller terminal gets the notice instead, as btop does.
pub const MIN_WIDTH: u16 = 80;
pub const MIN_HEIGHT: u16 = 24;

const AUTOSTART_DELAY_WIDTH: u16 = 8;
const PROFILE_COUNT_WIDTH: u16 = 11;
const PROFILE_DISABLE_WIDTH: u16 = 9;

const SERVICES_FULL_TABLE_WIDTH: u16 = 91;
const SERVICE_NAME_MIN_WIDTH: u16 = 30;
const SERVICE_STATE_WIDTH: u16 = 10;
const SERVICE_SUB_STATE_WIDTH: u16 = 10;
const SERVICE_ENABLED_WIDTH: u16 = 10;
const SERVICE_TIME_WIDTH: u16 = 12;
const SERVICE_TYPE_WIDTH: u16 = 10;
const SERVICE_DETAIL_HEIGHT: u16 = 9;
const PROFILES_NARROW_WIDTH: u16 = 100;
const BACKUPS_STACKED_WIDTH: u16 = 114;
const MAX_STATUS_ROWS: usize = 3;

pub fn fits(width: u16, height: u16) -> bool {
    width >= MIN_WIDTH && height >= MIN_HEIGHT
}

const ACCENT: Color = Color::Cyan;
const MUTED: Color = Color::DarkGray;
const OK: Color = Color::Green;
const WARN: Color = Color::Yellow;
const BAD: Color = Color::Red;
const SELECTED: Color = Color::Blue;

fn muted() -> Style {
    Style::new().fg(MUTED)
}

fn highlight() -> Style {
    Style::new()
        .fg(SELECTED)
        .add_modifier(Modifier::REVERSED | Modifier::BOLD)
}

fn panel(key: &str) -> Block<'static> {
    panel_titled(title(key))
}

fn panel_titled(title: String) -> Block<'static> {
    Block::bordered()
        .title(Line::from(title).style(Style::new().fg(ACCENT).bold()))
        .border_style(muted())
}

pub fn render(frame: &mut Frame, app: &App) {
    if !fits(frame.area().width, frame.area().height) {
        render_too_small(frame);
        return;
    }

    let (status_text, _) = status_line(app);
    let footer_height = 1 + status_rows(status_text, frame.area().width) as u16;
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(footer_height),
    ])
    .areas(frame.area());

    let tabs = Rect {
        x: header.x.saturating_add(1),
        y: header.y.saturating_add(1),
        width: header.width.saturating_sub(2),
        height: 1,
    };
    app.layout.set(UiLayout {
        tabs,
        ..UiLayout::default()
    });

    render_tabs(frame, app, header);
    render_body(frame, app, body);
    render_footer(frame, app, footer);
    render_info(frame, app);
    render_overlay(frame, app);
}

fn update_layout(app: &App, update: impl FnOnce(&mut UiLayout)) {
    let mut layout = app.layout.get();
    update(&mut layout);
    app.layout.set(layout);
}

fn render_too_small(frame: &mut Frame) {
    let full = frame.area();

    let lines = vec![
        Line::from(i18n::fill(
            i18n::t("tui_too_small_size"),
            &[
                &full.width.to_string(),
                &full.height.to_string(),
                &MIN_WIDTH.to_string(),
                &MIN_HEIGHT.to_string(),
            ],
        ))
        .style(muted()),
        Line::from(i18n::t("tui_too_small_hint")).style(muted()),
    ];

    let width = lines
        .iter()
        .map(|line| line_text(line).chars().count())
        .max()
        .unwrap_or(1) as u16
        + 2;
    let width = width.min(full.width);
    let area = centered_rect(width, block_height(&lines, width), full);
    frame.render_widget(Clear, area);

    let notice = Paragraph::new(lines)
        .block(panel("tui_too_small"))
        .wrap(Wrap { trim: false });
    frame.render_widget(notice, area);
}

fn render_tabs(frame: &mut Frame, app: &App, area: Rect) {
    let titles = Tab::ALL.iter().map(|tab| Line::from(tab.title()));
    let tabs = Tabs::new(titles)
        .block(panel_titled(" BootFN TUI ".to_string()))
        .select(app.tab.index())
        .highlight_style(Style::new().fg(ACCENT).bold().underlined())
        .divider("│")
        .style(muted());

    frame.render_widget(tabs, area);
}

fn render_body(frame: &mut Frame, app: &App, area: Rect) {
    match app.tab {
        Tab::Analysis => render_analysis(frame, app, area),
        Tab::Services => render_services(frame, app, area),
        Tab::Autostart => render_autostart(frame, app, area),
        Tab::Profiles => render_profiles(frame, app, area),
        Tab::Backups => render_backups(frame, app, area),
    }
}

fn render_analysis(frame: &mut Frame, app: &App, area: Rect) {
    let lines: Vec<Line> = app
        .analysis_lines()
        .iter()
        .map(|line| analysis_line(line))
        .collect();
    let (total_rows, visible_rows) = detail_metrics(&lines, area);
    let max_scroll = total_rows.saturating_sub(visible_rows);
    app.analysis_max_scroll.set(max_scroll);
    let scroll = app.analysis_scroll.min(max_scroll);

    frame.render_widget(
        Paragraph::new(lines)
            .block(panel("tab_analysis"))
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0)),
        area,
    );
    update_layout(app, |layout| {
        layout.list = area;
        layout.detail = Rect::default();
    });
}

fn analysis_line(line: &str) -> Line<'static> {
    if line.is_empty() {
        return Line::default();
    }

    let headings = [
        i18n::t("tui_system"),
        i18n::t("boot_suresi"),
        i18n::t("startup_optimizasyonu"),
        i18n::t("tui_slowest_services"),
    ];
    if headings.contains(&line) {
        return Line::from(line.to_string()).style(Style::new().fg(ACCENT).bold());
    }

    let body = line.trim_start();
    let pad = " ".repeat(line.len() - body.len());

    // Duration rows come before the indentation check: right-aligned short
    // durations are padded with spaces and can look as indented as a
    // suggestion.
    if let Some((time, name)) = body.split_once("  ")
        && system::parse_duration_seconds(time) > 0.0
    {
        return Line::from(vec![
            Span::raw(pad),
            Span::styled(format!("{time}  "), time_style(time)),
            Span::raw(name.to_string()),
        ]);
    }

    // Six-space indented lines are suggestions: never parse their text as a
    // "label: value" pair just because the sentence contains ": ".
    if pad.len() >= 6 {
        return Line::from(line.to_string()).style(muted());
    }

    if let Some((label, value)) = body.split_once(": ") {
        let value_style = if label == i18n::t("toplam_boot") {
            Style::new().fg(WARN).bold()
        } else {
            Style::new()
        };
        return Line::from(vec![
            Span::raw(pad),
            Span::styled(format!("{label}: "), muted()),
            Span::styled(value.to_string(), value_style),
        ]);
    }

    Line::from(line.to_string())
}

fn title(key: &str) -> String {
    format!(" {} ", i18n::t(key))
}

fn render_services(frame: &mut Frame, app: &App, area: Rect) {
    let Some(data) = &app.data else {
        frame.render_widget(
            Paragraph::new(status_text(app)).block(panel("tab_services")),
            area,
        );
        return;
    };

    if let Err(err) = &data.services {
        frame.render_widget(
            Paragraph::new(err.as_str())
                .style(Style::new().fg(BAD))
                .block(panel("tab_services"))
                .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }

    let visible = app.visible_services();
    let times = app.blame_times();

    let detail = service_detail_lines(visible.get(app.selected).copied(), &app.query);
    let filter_height = if app.searching || !app.query.is_empty() {
        2
    } else {
        1
    };
    let [filter_area, table_area, detail_area] = Layout::vertical([
        Constraint::Length(filter_height),
        Constraint::Min(3),
        Constraint::Length(service_detail_height(area.height)),
    ])
    .areas(area);

    render_filter_bar(frame, app, visible.len(), filter_area);

    let show_type = area.width >= SERVICES_FULL_TABLE_WIDTH;
    let header = {
        let mut labels = vec![
            i18n::t("service_name"),
            i18n::t("state"),
            i18n::t("sub_state"),
            i18n::t("tui_boot_config"),
            i18n::t("time"),
        ];
        if show_type {
            labels.push(i18n::t("tui_type"));
        }
        Row::new(labels)
    }
    .style(Style::new().fg(ACCENT).bold());
    let rows = visible.iter().map(|service| {
        let time = times.get(service.name.as_str()).copied().unwrap_or("-");
        let name = Line::from(highlight_spans(
            service.name.as_str(),
            &app.query,
            Style::new(),
        ));
        let mut cells = vec![
            Cell::from(name),
            Cell::from(state_label(&service.active)).style(state_style(&service.active)),
            Cell::from(state_label(&service.sub)).style(state_style(&service.sub)),
            Cell::from(state_label(&service.enabled)).style(state_style(&service.enabled)),
            Cell::from(time).style(time_style(time)),
        ];
        if show_type {
            cells.push(match service_db::lookup(&service.name) {
                Some(entry) => Cell::from(entry.service_type().label())
                    .style(service_type_style(entry.service_type())),
                None => Cell::from("-").style(muted()),
            });
        }
        Row::new(cells)
    });

    let mut widths = vec![
        Constraint::Min(SERVICE_NAME_MIN_WIDTH),
        Constraint::Length(SERVICE_STATE_WIDTH),
        Constraint::Length(SERVICE_SUB_STATE_WIDTH),
        Constraint::Length(SERVICE_ENABLED_WIDTH),
        Constraint::Length(SERVICE_TIME_WIDTH),
    ];
    if show_type {
        widths.push(Constraint::Length(SERVICE_TYPE_WIDTH));
    }
    let table = Table::new(rows, widths)
        .header(header)
        .block(panel_titled(services_title(app, visible.len())))
        .row_highlight_style(highlight())
        .highlight_symbol("> ");

    let mut state = TableState::default().with_selected(app.selected);
    frame.render_stateful_widget(table, table_area, &mut state);
    let list_offset = state.offset() as u16;

    update_layout(app, |layout| {
        layout.list = table_area;
        layout.list_offset = list_offset;
        layout.second_list = Rect::default();
        layout.detail = detail_area;
    });

    let (total_rows, visible_rows) = detail_metrics(&detail, detail_area);
    let max_scroll = total_rows.saturating_sub(visible_rows);
    app.service_detail_max_scroll.set(max_scroll);
    let scroll = app.service_detail_scroll.min(max_scroll);
    render_service_detail(frame, &detail, detail_area, scroll);
}

fn services_title(app: &App, visible_count: usize) -> String {
    let count = i18n::fill(
        i18n::t("tui_view_count"),
        &[
            &visible_count.to_string(),
            &app.view_total().to_string(),
            i18n::t("service_count"),
        ],
    );
    format!(" {} — {count} ", app.view.label())
}

fn render_filter_bar(frame: &mut Frame, app: &App, visible_count: usize, area: Rect) {
    let mut spans = Vec::new();
    let filters = [
        ("f", i18n::t("tui_status"), app.status_filter.label()),
        (
            "t",
            i18n::t("tui_type_filter"),
            app.service_type_filter.label(),
        ),
        ("s", i18n::t("tui_sort"), app.sort.label()),
    ];
    for (key, label, value) in filters {
        spans.push(Span::styled(format!("{key}: "), muted()));
        spans.push(Span::styled(format!("{label}="), muted()));
        spans.push(Span::styled(
            format!("{value}   "),
            Style::new().fg(ACCENT).bold(),
        ));
    }

    if app.searching || !app.query.is_empty() {
        let count_key = if visible_count == 1 {
            "tui_search_count_one"
        } else {
            "tui_search_count"
        };
        let count = i18n::fill(i18n::t(count_key), &[&visible_count.to_string()]);
        let search = Line::from(vec![
            Span::styled(format!("/{}", app.query), Style::new().fg(ACCENT).bold()),
            Span::styled(format!("  {count}"), muted()),
        ]);
        let [filters_area, search_area] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(area.height.saturating_sub(1)),
        ])
        .areas(area);
        frame.render_widget(Paragraph::new(Line::from(spans)), filters_area);
        frame.render_widget(Paragraph::new(search), search_area);
        return;
    }

    spans.push(Span::styled(
        format!("/ {}", i18n::t("tui_search")),
        muted(),
    ));
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_service_detail(frame: &mut Frame, lines: &[Line], area: Rect, scroll: u16) {
    let (total_rows, visible_rows) = detail_metrics(lines, area);
    let scroll = scroll.min(total_rows.saturating_sub(visible_rows));
    let title = detail_title(scroll, total_rows, visible_rows);
    frame.render_widget(
        Paragraph::new(lines.to_vec())
            .block(panel_titled(title))
            .wrap(Wrap { trim: true })
            .scroll((scroll, 0)),
        area,
    );
}

fn detail_metrics(lines: &[Line], area: Rect) -> (u16, u16) {
    let inner_width = area.width.saturating_sub(2) as usize;
    let visible_rows = area.height.saturating_sub(2);
    let total_rows: usize = lines
        .iter()
        .map(|line| wrapped_rows(&line_text(line), inner_width))
        .sum();
    (total_rows.min(u16::MAX as usize) as u16, visible_rows)
}

fn detail_title(scroll: u16, total_rows: u16, visible_rows: u16) -> String {
    if total_rows <= visible_rows {
        return title("tui_details");
    }
    let last = scroll.saturating_add(visible_rows).min(total_rows);
    format!(
        " {} {}-{}/{} ",
        i18n::t("tui_details"),
        scroll + 1,
        last,
        total_rows
    )
}

fn service_detail_lines<'a>(service: Option<&'a Service>, query: &str) -> Vec<Line<'a>> {
    let entry = service.and_then(|service| service_db::lookup(&service.name));
    service_detail_lines_with(service, entry, query)
}

fn service_detail_lines_with<'a>(
    service: Option<&'a Service>,
    entry: Option<&'a service_db::ServiceEntry>,
    query: &str,
) -> Vec<Line<'a>> {
    match (service, entry) {
        (Some(service), Some(entry)) => {
            let mut name = highlight_spans(service.name.as_str(), query, Style::new().bold());
            name.push(Span::raw(" "));
            name.push(Span::styled(
                format!("({})", entry.service_type().label()),
                service_type_style(entry.service_type()),
            ));
            vec![
                Line::from(name),
                Line::from(""),
                Line::from(highlight_spans(entry.description(), query, Style::new())),
                Line::from(highlight_spans(entry.suggestion_text(), query, muted())),
            ]
        }
        (Some(service), None) => {
            let mut lines = vec![Line::from(highlight_spans(
                service.name.as_str(),
                query,
                Style::new().bold(),
            ))];
            if !service.description.is_empty() {
                lines.push(Line::from(""));
                lines.push(Line::from(highlight_spans(
                    service.description.as_str(),
                    query,
                    Style::new(),
                )));
            }
            lines.push(Line::from(i18n::t("tui_no_kb_entry")).style(muted()));
            lines
        }
        _ => vec![Line::from(i18n::t("tui_no_service_selected")).style(muted())],
    }
}

fn match_ranges(text: &str, query: &str) -> Vec<(usize, usize)> {
    let lower_query: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if lower_query.is_empty() {
        return Vec::new();
    }
    let mut lowered: Vec<(usize, usize, char)> = Vec::new();
    for (start, character) in text.char_indices() {
        let end = start + character.len_utf8();
        for lower in character.to_lowercase() {
            lowered.push((start, end, lower));
        }
    }
    let mut ranges = Vec::new();
    let mut index = 0;
    while index + lower_query.len() <= lowered.len() {
        if lowered[index..index + lower_query.len()]
            .iter()
            .map(|(_, _, character)| *character)
            .eq(lower_query.iter().copied())
        {
            let start = lowered[index].0;
            let end = lowered[index + lower_query.len() - 1].1;
            ranges.push((start, end));
            index += lower_query.len();
        } else {
            index += 1;
        }
    }
    ranges
}

fn highlight_spans<'a>(text: &'a str, query: &str, base: Style) -> Vec<Span<'a>> {
    let ranges = match_ranges(text, query);
    if ranges.is_empty() {
        return vec![Span::styled(text, base)];
    }
    let mut spans = Vec::new();
    let mut position = 0;
    for (start, end) in ranges {
        if start > position {
            spans.push(Span::styled(&text[position..start], base));
        }
        spans.push(Span::styled(&text[start..end], base.fg(ACCENT).bold()));
        position = end;
    }
    if position < text.len() {
        spans.push(Span::styled(&text[position..], base));
    }
    spans
}

fn state_style(state: &str) -> Style {
    match state {
        "active" | "running" | "enabled" | "enabled-runtime" => Style::new().fg(OK),
        "activating" | "deactivating" | "reloading" => Style::new().fg(WARN),
        "failed" => Style::new().fg(BAD).bold(),
        "masked" | "masked-runtime" => Style::new().fg(WARN),
        _ => muted(),
    }
}

fn time_style(time: &str) -> Style {
    if system::parse_duration_seconds(time) >= 1.0 {
        Style::new().fg(WARN)
    } else {
        muted()
    }
}

fn service_type_style(service_type: service_db::ServiceType) -> Style {
    match service_type {
        service_db::ServiceType::Critical => Style::new().fg(BAD).bold(),
        service_db::ServiceType::Required => Style::new().fg(WARN),
        service_db::ServiceType::Suggestion => Style::new().fg(OK),
    }
}

fn detail_line(label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label}: "), muted()),
        Span::raw(value.to_string()),
    ])
}

fn render_autostart(frame: &mut Frame, app: &App, area: Rect) {
    let block = panel("tab_autostart");

    if let Some(error) = app.autostart_error() {
        frame.render_widget(
            Paragraph::new(error)
                .style(Style::new().fg(BAD))
                .block(block)
                .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }

    let entries = app.autostart_entries();

    if entries.is_empty() {
        frame.render_widget(
            Paragraph::new(i18n::t("no_autostart_apps"))
                .style(muted())
                .block(block)
                .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }

    let detail = autostart_detail_lines(app.selected_autostart());
    let [list_area, detail_area] = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(detail_height(&detail, area.width, area.height)),
    ])
    .areas(area);

    let delays: Vec<String> = entries
        .iter()
        .map(|entry| entry.delay.to_string())
        .collect();
    let rows = entries.iter().enumerate().map(|(index, entry)| {
        Row::new(vec![
            Cell::from(entry.name.as_str()),
            Cell::from(enabled_label(entry.enabled)).style(enabled_style(entry.enabled)),
            Cell::from(delays[index].as_str()).style(delay_style(entry.delay)),
            Cell::from(entry.exec.as_str()).style(muted()),
        ])
    });

    let header = Row::new([
        i18n::t("tui_name"),
        i18n::t("state"),
        i18n::t("delay"),
        i18n::t("komut"),
    ])
    .style(Style::new().fg(ACCENT).bold());
    let table = Table::new(
        rows,
        [
            Constraint::Min(20),
            Constraint::Length(9),
            Constraint::Length(AUTOSTART_DELAY_WIDTH),
            Constraint::Min(20),
        ],
    )
    .header(header)
    .block(block)
    .row_highlight_style(highlight())
    .highlight_symbol("> ");

    let mut state = TableState::default().with_selected(app.autostart_selected);
    frame.render_stateful_widget(table, list_area, &mut state);
    let list_offset = state.offset() as u16;

    update_layout(app, |layout| {
        layout.list = list_area;
        layout.list_offset = list_offset;
        layout.second_list = Rect::default();
        layout.detail = detail_area;
    });

    let (total_rows, visible_rows) = detail_metrics(&detail, detail_area);
    let max_scroll = total_rows.saturating_sub(visible_rows);
    app.autostart_detail_max_scroll.set(max_scroll);
    let scroll = app.autostart_detail_scroll.min(max_scroll);
    render_autostart_detail(frame, &detail, detail_area, scroll);
}

fn render_autostart_detail(frame: &mut Frame, lines: &[Line], area: Rect, scroll: u16) {
    let (total_rows, visible_rows) = detail_metrics(lines, area);
    let scroll = scroll.min(total_rows.saturating_sub(visible_rows));
    let title = detail_title(scroll, total_rows, visible_rows);
    frame.render_widget(
        Paragraph::new(lines.to_vec())
            .block(panel_titled(title))
            .wrap(Wrap { trim: true })
            .scroll((scroll, 0)),
        area,
    );
}

fn autostart_detail_lines(entry: Option<&AutostartEntry>) -> Vec<Line<'_>> {
    match entry {
        Some(entry) => vec![
            Line::from(entry.name.as_str()).bold(),
            detail_line(i18n::t("komut"), &entry.exec),
            Line::from(vec![
                Span::styled(format!("{}: ", i18n::t("delay")), muted()),
                Span::styled(
                    format!("{}{}", entry.delay, i18n::t("tui_second")),
                    delay_style(entry.delay),
                ),
                Span::raw("    "),
                Span::styled(format!("{}: ", i18n::t("state")), muted()),
                Span::styled(enabled_label(entry.enabled), enabled_style(entry.enabled)),
            ]),
            detail_line(i18n::t("tui_file"), &entry.path.display().to_string()),
        ],
        None => vec![Line::from(i18n::t("tui_no_entry_selected")).style(muted())],
    }
}

fn enabled_label(enabled: bool) -> &'static str {
    if enabled {
        i18n::t("tui_enabled")
    } else {
        i18n::t("tui_disabled")
    }
}

fn enabled_style(enabled: bool) -> Style {
    if enabled {
        Style::new().fg(OK)
    } else {
        muted()
    }
}

fn delay_style(delay: u32) -> Style {
    if delay > 0 {
        Style::new().fg(ACCENT)
    } else {
        muted()
    }
}

fn state_key(state: &str) -> Option<&'static str> {
    match state {
        "active" => Some("filter_active"),
        "inactive" => Some("filter_inactive"),
        "failed" => Some("tui_state_failed"),
        "masked" | "masked-runtime" => Some("filter_masked"),
        "enabled" | "enabled-runtime" => Some("tui_state_enabled"),
        "disabled" => Some("tui_state_disabled"),
        "static" => Some("tui_state_static"),
        "indirect" => Some("tui_state_indirect"),
        "generated" => Some("tui_state_generated"),
        "running" => Some("tui_state_running"),
        "exited" => Some("tui_state_exited"),
        "dead" => Some("tui_state_dead"),
        "plugged" => Some("tui_state_plugged"),
        "mounted" => Some("tui_state_mounted"),
        "linked" => Some("tui_state_linked"),
        "waiting" => Some("tui_state_waiting"),
        "listening" => Some("tui_state_listening"),
        "activating" => Some("tui_state_activating"),
        "deactivating" => Some("tui_state_deactivating"),
        "reloading" => Some("tui_state_reloading"),
        "auto-restart" => Some("tui_state_auto_restart"),
        "unknown" => Some("tui_state_unknown"),
        "alias" => Some("tui_state_alias"),
        "transient" => Some("tui_state_transient"),
        "bad" => Some("tui_state_bad"),
        "start" => Some("tui_state_start"),
        "stop" => Some("tui_state_stop"),
        "mounting" => Some("tui_state_mounting"),
        "unmounting" => Some("tui_state_unmounting"),
        "maintenance" => Some("tui_state_maintenance"),
        _ => None,
    }
}

fn state_label(state: &str) -> &str {
    state_key(state).map_or(state, |key| i18n::t(key))
}

fn render_profiles(frame: &mut Frame, app: &App, area: Rect) {
    let list_width = if area.width < PROFILES_NARROW_WIDTH {
        area.width * 3 / 5
    } else {
        area.width / 2
    };
    let [list_area, detail_area] =
        Layout::horizontal([Constraint::Length(list_width), Constraint::Min(0)]).areas(area);

    let builtin_rows = profiles::ids().len() as u16 + 3;
    let [builtin_area, custom_area] =
        Layout::vertical([Constraint::Length(builtin_rows), Constraint::Min(4)]).areas(list_area);

    let builtin_offset = render_profile_list(frame, app, builtin_area);
    let custom_offset = render_custom_profile_list(frame, app, custom_area);
    render_profile_detail(frame, app, detail_area);
    update_layout(app, |layout| {
        layout.list = builtin_area;
        layout.list_offset = builtin_offset;
        layout.second_list = custom_area;
        layout.second_list_offset = custom_offset;
        layout.detail = detail_area;
    });
}

fn render_backups(frame: &mut Frame, app: &App, area: Rect) {
    if let Some(error) = app.backups_error() {
        frame.render_widget(
            Paragraph::new(error)
                .style(Style::new().fg(BAD))
                .block(panel("backup_noktalari"))
                .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }

    if area.width < BACKUPS_STACKED_WIDTH {
        let max_list_height = area.height.saturating_sub(6).max(4);
        let list_height = (app.backups().len() as u16 + 3).clamp(4, max_list_height);
        let [list_area, detail_area] =
            Layout::vertical([Constraint::Length(list_height), Constraint::Min(4)]).areas(area);
        let list_offset = render_backup_list(frame, app, list_area);
        render_backup_detail(frame, app, detail_area);
        update_layout(app, |layout| {
            layout.list = list_area;
            layout.list_offset = list_offset;
            layout.second_list = Rect::default();
            layout.detail = detail_area;
        });
        return;
    }

    let [list_area, detail_area] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(area);

    let list_offset = render_backup_list(frame, app, list_area);
    render_backup_detail(frame, app, detail_area);
    update_layout(app, |layout| {
        layout.list = list_area;
        layout.list_offset = list_offset;
        layout.second_list = Rect::default();
        layout.detail = detail_area;
    });
}

fn render_profile_list(frame: &mut Frame, app: &App, area: Rect) -> u16 {
    let ids = profiles::ids();
    let names: Vec<&str> = ids
        .iter()
        .map(|id| {
            profiles::data()
                .profiles
                .get(*id)
                .map_or(*id, |profile| profile.name())
        })
        .collect();
    let counts: Vec<(String, String)> = ids
        .iter()
        .map(|id| {
            let (enable, disable) = profiles::selections(id);
            (enable.len().to_string(), disable.len().to_string())
        })
        .collect();

    let rows = ids.iter().enumerate().map(|(index, _)| {
        Row::new(vec![
            Cell::from(names[index]),
            Cell::from(counts[index].0.as_str()).style(Style::new().fg(OK)),
            Cell::from(counts[index].1.as_str()).style(Style::new().fg(WARN)),
        ])
    });

    let table = Table::new(
        rows,
        [
            Constraint::Min(14),
            Constraint::Length(PROFILE_COUNT_WIDTH),
            Constraint::Length(PROFILE_DISABLE_WIDTH),
        ],
    )
    .header(
        Row::new([
            i18n::t("tui_profile"),
            i18n::t("tui_enable_count"),
            i18n::t("tui_disable_count"),
        ])
        .style(Style::new().fg(ACCENT).bold()),
    )
    .block(panel("profiller_title"))
    .row_highlight_style(highlight())
    .highlight_symbol("> ");

    let selected = (app.profiles_selected < ids.len()).then_some(app.profiles_selected);
    let mut state = TableState::default().with_selected(selected);
    frame.render_stateful_widget(table, area, &mut state);
    state.offset() as u16
}

fn render_custom_profile_list(frame: &mut Frame, app: &App, area: Rect) -> u16 {
    let block = panel("user_custom_profilleri");

    if let Some(error) = app.custom_profiles_error() {
        frame.render_widget(
            Paragraph::new(error)
                .style(Style::new().fg(BAD))
                .block(block)
                .wrap(Wrap { trim: true }),
            area,
        );
        return 0;
    }

    let profiles = app.custom_profiles();

    if profiles.is_empty() {
        frame.render_widget(
            Paragraph::new(i18n::t("no_custom_profiles"))
                .style(muted())
                .block(block)
                .wrap(Wrap { trim: true }),
            area,
        );
        return 0;
    }

    let rows = profiles.iter().map(|profile| {
        Row::new(vec![
            Cell::from(profile.name.as_str()),
            Cell::from(profile.services.len().to_string()).style(muted()),
        ])
    });

    let table = Table::new(rows, [Constraint::Min(12), Constraint::Length(13)])
        .header(
            Row::new([i18n::t("tui_profile"), i18n::t("service_kurali")])
                .style(Style::new().fg(ACCENT).bold()),
        )
        .block(block)
        .row_highlight_style(highlight())
        .highlight_symbol("> ");

    let selected = app.profiles_selected.checked_sub(profiles::ids().len());
    let mut state = TableState::default().with_selected(selected);
    frame.render_stateful_widget(table, area, &mut state);
    state.offset() as u16
}

fn render_backup_list(frame: &mut Frame, app: &App, area: Rect) -> u16 {
    let backups = app.backups();
    let counts: Vec<String> = backups
        .iter()
        .map(|backup| backup.services.len().to_string())
        .collect();

    let rows = backups.iter().enumerate().map(|(index, backup)| {
        Row::new(vec![
            Cell::from(backup.name.as_str()),
            Cell::from(counts[index].as_str()).style(muted()),
        ])
    });

    let table = Table::new(rows, [Constraint::Min(20), Constraint::Length(12)])
        .header(
            Row::new([i18n::t("tui_backup"), i18n::t("tui_services")])
                .style(Style::new().fg(ACCENT).bold()),
        )
        .block(panel("backup_noktalari"))
        .row_highlight_style(highlight())
        .highlight_symbol("> ");

    let mut state = TableState::default().with_selected(Some(app.backups_selected));
    frame.render_stateful_widget(table, area, &mut state);
    state.offset() as u16
}

fn render_profile_form(frame: &mut Frame, app: &App) {
    let name_pointer = if app.profile_form_index == 0 {
        ">"
    } else {
        " "
    };
    let mut lines = vec![
        Line::from(i18n::t("yeni_profile_name_girin")),
        Line::from(vec![
            Span::raw(format!("{name_pointer} ")),
            Span::styled(format!("{}: ", i18n::t("profile_name_lbl")), muted()),
            Span::styled(app.profile_name.as_str(), Style::new().fg(ACCENT)),
        ]),
        Line::from(""),
        Line::from(format!(
            "{}  {}",
            i18n::t("service_kurallari_lbl"),
            i18n::t("service_kurallari_sub")
        ))
        .style(muted()),
    ];

    for (index, (_, label_key)) in custom_profiles::CANDIDATES.iter().enumerate() {
        let rule = app
            .profile_form_rules
            .get(index)
            .copied()
            .unwrap_or(custom_profiles::RuleChoice::Skip);
        let pointer = if app.profile_form_index == index + 1 {
            ">"
        } else {
            " "
        };
        let (mark, mark_style) = match rule {
            custom_profiles::RuleChoice::Skip => (" ", muted()),
            custom_profiles::RuleChoice::Enable => ("+", Style::new().fg(OK).bold()),
            custom_profiles::RuleChoice::Disable => ("-", Style::new().fg(WARN).bold()),
        };
        lines.push(Line::from(vec![
            Span::raw(format!("{pointer} [")),
            Span::styled(mark, mark_style),
            Span::raw(format!("] {}", i18n::t(label_key))),
        ]));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(i18n::t("tui_bar_profile_form")).style(muted()));

    let area = centered_rect(64, block_height(&lines, 64), frame.area());
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines)
            .block(panel("yeni_custom_profile_btn"))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn render_profile_detail(frame: &mut Frame, app: &App, area: Rect) {
    let lines = profile_detail_lines(app);
    let (total_rows, visible_rows) = detail_metrics(&lines, area);
    let max_scroll = total_rows.saturating_sub(visible_rows);
    app.profile_detail_max_scroll.set(max_scroll);
    let scroll = app.profile_detail_scroll.min(max_scroll);
    let title = detail_title(scroll, total_rows, visible_rows);
    frame.render_widget(
        Paragraph::new(lines)
            .block(panel_titled(title))
            .wrap(Wrap { trim: true })
            .scroll((scroll, 0)),
        area,
    );
}

fn profile_detail_lines(app: &App) -> Vec<Line<'_>> {
    if let Some(profile) = app.selected_custom_profile() {
        return custom_profile_lines(app, profile);
    }

    let Some(id) = app.selected_profile() else {
        return vec![Line::from(i18n::t("tui_no_profile_selected")).style(muted())];
    };

    let profile = profiles::data().profiles.get(id);
    let name = profile.map_or(id, |profile| profile.name());
    let description = profile.map_or("", |profile| profile.description());

    let savings = app.profile_savings(id);
    let mut lines = vec![
        Line::from(i18n::fill(i18n::t("tui_profile_label"), &[name])).bold(),
        Line::from(description).style(muted()),
        Line::from(""),
        Line::from(savings_line(savings)).style(savings_style(savings)),
        Line::from(""),
    ];

    for line in checklist_lines(profiles::checklist(id)) {
        lines.push(line);
    }
    lines
}

fn custom_profile_lines<'a>(app: &'a App, profile: &'a CustomProfile) -> Vec<Line<'a>> {
    let savings = app.custom_profile_savings(profile);
    let mut lines = vec![
        Line::from(profile.name.as_str()).bold(),
        Line::from(format!(
            "{} {}",
            profile.services.len(),
            i18n::t("service_kurali")
        ))
        .style(muted()),
        Line::from(""),
        Line::from(savings_line(savings)).style(savings_style(savings)),
        Line::from(""),
        detail_line(i18n::t("tui_file"), &profile.path.display().to_string()),
    ];

    for line in checklist_lines(profiles::checklist_of(profile.services.iter())) {
        lines.push(line);
    }
    lines
}

fn checklist_lines<'a>(items: Vec<(bool, &'a str)>) -> Vec<Line<'a>> {
    items
        .into_iter()
        .map(|(enable, label)| {
            let (mark, style) = if enable {
                ("✔", Style::new().fg(OK).bold())
            } else {
                ("✘", Style::new().fg(BAD).bold())
            };
            Line::from(vec![
                Span::styled(mark, style),
                Span::raw(format!("  {label}")),
            ])
        })
        .collect()
}

fn render_backup_detail(frame: &mut Frame, app: &App, area: Rect) {
    let lines = match app.selected_backup() {
        Some(backup) => vec![
            Line::from(backup.name.as_str()).bold(),
            Line::from(i18n::fill(i18n::t("tui_saved"), &[&backup.timestamp])).style(muted()),
            detail_line(i18n::t("tui_services"), &backup.services.len().to_string()),
            detail_line(i18n::t("tui_file"), &backup.path.display().to_string()),
        ],
        None => vec![Line::from(i18n::t("tui_create_backup_hint")).style(muted())],
    };

    let (total_rows, visible_rows) = detail_metrics(&lines, area);
    let max_scroll = total_rows.saturating_sub(visible_rows);
    app.backup_detail_max_scroll.set(max_scroll);
    let scroll = app.backup_detail_scroll.min(max_scroll);
    let title = detail_title(scroll, total_rows, visible_rows);
    frame.render_widget(
        Paragraph::new(lines)
            .block(panel_titled(title))
            .wrap(Wrap { trim: true })
            .scroll((scroll, 0)),
        area,
    );
}

fn savings_style(seconds: f64) -> Style {
    if seconds > 0.05 {
        Style::new().fg(OK).bold()
    } else {
        muted()
    }
}

fn savings_line(seconds: f64) -> String {
    let unit = i18n::t("tui_second");
    if seconds > 0.05 {
        format!("{}: ~{seconds:.1}{unit}", i18n::t("tahmini_saving"))
    } else {
        format!("{}: < 0.1{unit}", i18n::t("tahmini_saving"))
    }
}

fn status_line(app: &App) -> (&str, Style) {
    match (&app.message, app.running) {
        (Some(message), _) => (
            message.as_str(),
            match app.level {
                Level::Success => Style::new().fg(OK),
                Level::Error => Style::new().fg(BAD).bold(),
                Level::Info => Style::new(),
            },
        ),
        (None, true) => (i18n::t("tui_running"), Style::new().fg(WARN)),
        (None, false) => (i18n::t("tui_bar_global"), muted()),
    }
}

fn status_rows(text: &str, width: u16) -> usize {
    let width = width.max(1) as usize;
    let rows: usize = text.lines().map(|line| wrapped_rows(line, width)).sum();
    rows.clamp(1, MAX_STATUS_ROWS)
}

fn render_footer(frame: &mut Frame, app: &App, area: Rect) {
    let [keys, status] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(area.height.saturating_sub(1)),
    ])
    .areas(area);

    frame.render_widget(Paragraph::new(action_hints(app)).style(muted()), keys);

    let (status_text, style) = status_line(app);
    frame.render_widget(
        Paragraph::new(status_text)
            .style(style)
            .wrap(Wrap { trim: false }),
        status,
    );
}

fn action_hints(app: &App) -> &'static str {
    match app.overlay {
        Overlay::Menu => return i18n::t("tui_bar_menu"),
        Overlay::Confirm => return i18n::t("tui_bar_confirm"),
        Overlay::Password => return i18n::t("tui_bar_password"),
        Overlay::Form => return i18n::t("tui_bar_form"),
        Overlay::Delay => return i18n::t("tui_bar_delay"),
        Overlay::ProfileForm => return i18n::t("tui_bar_profile_form"),
        Overlay::Language => return i18n::t("tui_bar_language"),
        Overlay::None => {}
    }

    if app.info.is_some() {
        return i18n::t("tui_bar_info");
    }

    match app.tab {
        Tab::Analysis => i18n::t("tui_bar_analysis"),
        Tab::Services => i18n::t("tui_bar_services"),
        Tab::Autostart => i18n::t("tui_bar_autostart"),
        Tab::Profiles => i18n::t("tui_bar_profiles"),
        Tab::Backups => i18n::t("tui_bar_backups"),
    }
}

fn render_overlay(frame: &mut Frame, app: &App) {
    match app.overlay {
        Overlay::None => {}
        Overlay::Menu => render_action_menu(frame, app),
        Overlay::Confirm => render_confirm(frame, app),
        Overlay::Password => render_password(frame, app),
        Overlay::Form => render_form(frame, app),
        Overlay::ProfileForm => render_profile_form(frame, app),
        Overlay::Delay => render_delay(frame, app),
        Overlay::Language => render_language(frame, app),
    }
}

fn render_language(frame: &mut Frame, app: &App) {
    let area = centered_rect(30, Lang::ALL.len() as u16 + 2, frame.area());
    frame.render_widget(Clear, area);

    let items = Lang::ALL.iter().map(|lang| Line::from(lang.native_name()));
    let list = List::new(items)
        .block(panel("tui_language_title"))
        .highlight_style(highlight())
        .highlight_symbol("> ");

    let mut state = ListState::default().with_selected(Some(app.language_index));
    frame.render_stateful_widget(list, area, &mut state);
}

fn render_action_menu(frame: &mut Frame, app: &App) {
    let service = app.selected_service();
    let unit = service
        .map(|service| service.name.as_str())
        .unwrap_or(i18n::t("service_name"));
    let actions = app.available_actions();
    let locked = service.is_some_and(|service| is_locked_enabled_state(&service.enabled));

    let mut header_lines = Vec::new();
    if let Some(service) = service {
        header_lines.push(
            Line::from(format!(
                "{} · {} · {}",
                state_label(&service.active),
                state_label(&service.sub),
                state_label(&service.enabled)
            ))
            .style(muted()),
        );
    }
    if locked {
        header_lines.push(Line::from(i18n::t("tui_locked_unit_hint")).style(muted()));
    }

    let width = frame.area().width.saturating_sub(8).clamp(40, 72);
    let height = (actions.len() as u16 + header_lines.len() as u16 + 2).min(frame.area().height);
    let area = centered_rect(width, height, frame.area());
    frame.render_widget(Clear, area);

    let block = panel_titled(format!(" {unit} "));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let [header_area, list_area] = Layout::vertical([
        Constraint::Length(header_lines.len() as u16),
        Constraint::Min(0),
    ])
    .areas(inner);
    if !header_lines.is_empty() {
        frame.render_widget(Paragraph::new(header_lines), header_area);
    }

    let items = actions.iter().map(|action| Line::from(action.label()));
    let list = List::new(items)
        .highlight_style(highlight())
        .highlight_symbol("> ");

    let mut state = ListState::default().with_selected(Some(app.menu_index));
    frame.render_stateful_widget(list, list_area, &mut state);
}

fn render_confirm(frame: &mut Frame, app: &App) {
    let prompt = app.confirmation_prompt();
    let keys = i18n::t("tui_confirm_keys");

    let width = frame.area().width.min(50);
    let inner_width = width.saturating_sub(2).max(1) as usize;
    let keys_rows = wrapped_rows(keys, inner_width) as u16;
    let height =
        (wrapped_rows(&prompt, inner_width) as u16 + keys_rows + 3).min(frame.area().height);

    let area = centered_rect(width, height, frame.area());
    frame.render_widget(Clear, area);

    let block = panel("tui_confirm");
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let [prompt_area, _, keys_area] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(keys_rows),
    ])
    .areas(inner);

    frame.render_widget(
        Paragraph::new(prompt).wrap(Wrap { trim: true }),
        prompt_area,
    );
    frame.render_widget(Paragraph::new(keys).style(muted()), keys_area);
}

fn render_form(frame: &mut Frame, app: &App) {
    let labels = [i18n::t("tui_name"), i18n::t("komut")];

    let mut lines = Vec::new();
    for (index, label) in labels.iter().enumerate() {
        let value = app.form_values.get(index).map(String::as_str).unwrap_or("");
        let marker = if index == app.form_index { ">" } else { " " };
        lines.push(Line::from(format!("{marker} {label}: {value}")));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(i18n::t("tui_bar_form")).style(muted()));

    let area = centered_rect(60, block_height(&lines, 60), frame.area());
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines)
            .block(panel("tui_new_autostart"))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn render_password(frame: &mut Frame, app: &App) {
    let masked = "*".repeat(app.password_input.chars().count());
    let lines = vec![
        Line::from(i18n::t("tui_sudo_password")),
        Line::from(masked).bold(),
        Line::from(""),
        Line::from(i18n::t("tui_password_keys")).style(muted()),
    ];

    let area = centered_rect(40, block_height(&lines, 40), frame.area());
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines)
            .block(panel("tui_authentication"))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn render_delay(frame: &mut Frame, app: &App) {
    let lines = vec![
        Line::from(i18n::t("tui_delay_prompt")),
        Line::from(format!("{}{}", app.delay_input, i18n::t("tui_second"))).bold(),
        Line::from(""),
        Line::from(i18n::t("tui_delay_keys")).style(muted()),
    ];

    let area = centered_rect(40, block_height(&lines, 40), frame.area());
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines)
            .block(panel("delay"))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn render_info(frame: &mut Frame, app: &App) {
    let Some(info) = &app.info else {
        return;
    };

    let full = frame.area();
    let area = centered_rect(
        full.width.saturating_sub(4),
        full.height.saturating_sub(2),
        full,
    );
    frame.render_widget(Clear, area);

    let text: Vec<Line> = info
        .lines
        .iter()
        .map(|line| Line::from(line.as_str()))
        .collect();
    let (total_rows, visible_rows) = detail_metrics(&text, area);
    let max_scroll = total_rows.saturating_sub(visible_rows);
    app.info_max_scroll.set(max_scroll);
    let scroll = info.scroll.min(max_scroll);
    let paragraph = Paragraph::new(text)
        .block(panel_titled(format!(
            " {} — {} ",
            info.title,
            i18n::t("tui_info_hint")
        )))
        .scroll((scroll, 0))
        .wrap(Wrap { trim: false });

    frame.render_widget(paragraph, area);
}

fn line_text(line: &Line) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

fn block_height(lines: &[Line], width: u16) -> u16 {
    let inner = width.saturating_sub(2).max(1) as usize;
    let rows: usize = lines
        .iter()
        .map(|line| wrapped_rows(&line_text(line), inner))
        .sum();
    rows as u16 + 2
}

fn detail_height(lines: &[Line], width: u16, area_height: u16) -> u16 {
    block_height(lines, width)
        .min(area_height.saturating_sub(4))
        .max(4)
}

fn service_detail_height(area_height: u16) -> u16 {
    SERVICE_DETAIL_HEIGHT
        .min(area_height.saturating_sub(4))
        .max(4)
}

// Must match `Paragraph`'s greedy wrap: runs of spaces stay inside a row.
fn wrapped_rows(text: &str, width: usize) -> usize {
    if width == 0 {
        return 1;
    }

    let mut rows = 1;
    let mut column = 0;
    let mut gap = 0;

    for part in text.split(' ') {
        if part.is_empty() {
            gap += 1;
            continue;
        }

        let length = Span::raw(part).width();
        if column == 0 {
            column = length;
        } else if column + gap + length <= width {
            column += gap + length;
        } else {
            rows += 1;
            column = length;
        }

        while column > width {
            rows += 1;
            column -= width;
        }

        gap = 1;
    }

    rows
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

fn status_text(app: &App) -> &'static str {
    if app.loading {
        i18n::t("tui_loading")
    } else {
        i18n::t("tui_no_data")
    }
}

#[cfg(test)]
mod tests;
