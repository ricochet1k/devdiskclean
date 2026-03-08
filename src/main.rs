mod models;
mod cleaners;
mod utils;

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;
use crate::cleaners::{
    Cleaner, 
    node::NodeCleaner, 
    rust::RustCleaner, 
    xcode::XcodeCleaner, 
    cargo::CargoCacheCleaner
};
use crate::models::{DiscoveryResult, RiskLevel};
use clap::Parser;
use ignore::WalkBuilder;
use human_bytes::human_bytes;
use anyhow::Result;
use chrono::Utc;
use indicatif::{ProgressBar, ProgressStyle};
use ratatui::{
    backend::CrosstermBackend,
    widgets::{Block, Borders, Table, Row, Cell, TableState, Paragraph, Clear},
    layout::{Layout, Constraint, Direction, Rect},
    style::{Style, Color, Modifier},
    text::{Span, Line},
    Terminal,
};
use crossterm::{
    event::{self, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use sysinfo::{Disks};

const MIN_SIZE_THRESHOLD: u64 = 1_000_000; // 1MB
const BIG_WIN_THRESHOLD: u64 = 250_000_000; // 250MB
const STALE_THRESHOLD_DAYS: i64 = 30;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// The directory to scan for projects
    #[arg(short, long, default_value = ".")]
    path: PathBuf,

    /// Skip global system-level checks (Xcode, package caches, etc.)
    #[arg(long, default_value_t = false)]
    skip_global: bool,

    /// Only suggest deleting items not accessed in this many days
    #[arg(short, long)]
    days: Option<u64>,

    /// Show small items (less than 1MB)
    #[arg(short, long, default_value_t = false)]
    all: bool,

    /// Non-interactive mode: actually delete all discovered files
    #[arg(short = 'x', long, default_value_t = false)]
    delete: bool,
}

#[derive(Clone)]
enum DisplayRow {
    Header(String),
    Item(DiscoveryResult, bool), // Result, is_selected
}

struct App {
    display_rows: Vec<DisplayRow>,
    state: TableState,
    confirming_delete: bool,
    status_message: Option<(String, std::time::Instant)>,
    disk_free: Option<u64>,
}

impl App {
    fn new(results: Vec<DiscoveryResult>, root_path: &Path) -> App {
        let mut high_risk = Vec::new();
        let mut big_wins = Vec::new();
        let mut old = Vec::new();
        let mut general = Vec::new();

        for r in results {
            let stale_days = r.last_accessed
                .map(|t| Utc::now().signed_duration_since(t).num_days())
                .unwrap_or(0);

            if r.risk_level == RiskLevel::High {
                high_risk.push(r);
            } else if r.size >= BIG_WIN_THRESHOLD {
                big_wins.push(r);
            } else if stale_days >= STALE_THRESHOLD_DAYS {
                old.push(r);
            } else {
                general.push(r);
            }
        }

        let sort_size = |a: &DiscoveryResult, b: &DiscoveryResult| b.size.cmp(&a.size);
        high_risk.sort_by(sort_size);
        big_wins.sort_by(sort_size);
        old.sort_by(sort_size);
        general.sort_by(sort_size);

        let mut display_rows = Vec::new();
        if !high_risk.is_empty() {
            display_rows.push(DisplayRow::Header("⚠️  HIGH RISK (Manual Selection Required)".to_string()));
            for r in high_risk { display_rows.push(DisplayRow::Item(r, false)); }
        }
        if !big_wins.is_empty() {
            display_rows.push(DisplayRow::Header("💰 BIG WINS (> 250MB)".to_string()));
            for r in big_wins { display_rows.push(DisplayRow::Item(r, false)); }
        }
        if !old.is_empty() {
            display_rows.push(DisplayRow::Header("📅 OLD & STALE (> 30 Days)".to_string()));
            for r in old { display_rows.push(DisplayRow::Item(r, false)); }
        }
        if !general.is_empty() {
            display_rows.push(DisplayRow::Header("📁 GENERAL CLUTTER".to_string()));
            for r in general { display_rows.push(DisplayRow::Item(r, false)); }
        }

        let mut state = TableState::default();
        if !display_rows.is_empty() {
            state.select(Some(0));
        }

        // Get free disk space
        let mut disk_free = None;
        let disks = Disks::new_with_refreshed_list();
        if let Some(disk) = disks.iter().find(|d| root_path.starts_with(d.mount_point())) {
            disk_free = Some(disk.available_space());
        }

        App { 
            display_rows, 
            state, 
            confirming_delete: false,
            status_message: None,
            disk_free,
        }
    }

    fn next(&mut self) {
        if self.confirming_delete { return; }
        let i = match self.state.selected() {
            Some(i) => if i >= self.display_rows.len() - 1 { i } else { i + 1 },
            None => 0,
        };
        self.state.select(Some(i));
    }

    fn previous(&mut self) {
        if self.confirming_delete { return; }
        let i = match self.state.selected() {
            Some(i) => if i == 0 { 0 } else { i - 1 },
            None => 0,
        };
        self.state.select(Some(i));
    }

    fn page_down(&mut self) {
        if self.confirming_delete { return; }
        let i = match self.state.selected() {
            Some(i) => (i + 10).min(self.display_rows.len() - 1),
            None => 0,
        };
        self.state.select(Some(i));
    }

    fn page_up(&mut self) {
        if self.confirming_delete { return; }
        let i = match self.state.selected() {
            Some(i) => i.saturating_sub(10),
            None => 0,
        };
        self.state.select(Some(i));
    }

    fn toggle(&mut self) {
        if self.confirming_delete { return; }
        if let Some(i) = self.state.selected() {
            match &mut self.display_rows[i] {
                DisplayRow::Item(_, selected) => *selected = !*selected,
                DisplayRow::Header(title) => {
                    if title.contains("HIGH RISK") { return; }

                    let mut item_indices = Vec::new();
                    for j in (i + 1)..self.display_rows.len() {
                        match &self.display_rows[j] {
                            DisplayRow::Item(_, _) => item_indices.push(j),
                            DisplayRow::Header(_) => break,
                        }
                    }

                    if item_indices.is_empty() { return; }

                    let any_unselected = item_indices.iter().any(|&idx| {
                        if let DisplayRow::Item(_, s) = &self.display_rows[idx] { !*s } else { false }
                    });

                    for idx in item_indices {
                        if let DisplayRow::Item(_, s) = &mut self.display_rows[idx] {
                            *s = any_unselected;
                        }
                    }
                }
            }
        }
    }

    fn delete_selected(&mut self) -> Result<()> {
        let to_delete: Vec<(usize, PathBuf)> = self.display_rows.iter().enumerate()
            .filter_map(|(i, row)| match row {
                DisplayRow::Item(r, true) => Some((i, r.path.clone())),
                _ => None,
            })
            .collect();

        let count = to_delete.len();
        let mut success_count = 0;

        for (_, path) in to_delete {
            if path.exists() {
                if path.is_dir() {
                    std::fs::remove_dir_all(&path)?;
                } else {
                    std::fs::remove_file(&path)?;
                }
                success_count += 1;
            }
        }

        self.display_rows.retain(|row| match row {
            DisplayRow::Item(_, selected) => !*selected,
            DisplayRow::Header(_) => true,
        });

        let mut cleaned_rows = Vec::new();
        for i in 0..self.display_rows.len() {
            if let DisplayRow::Header(_) = &self.display_rows[i] {
                let has_items = (i + 1 < self.display_rows.len()) && 
                    matches!(&self.display_rows[i + 1], DisplayRow::Item(_, _));
                if has_items {
                    cleaned_rows.push(self.display_rows[i].clone());
                }
            } else {
                cleaned_rows.push(self.display_rows[i].clone());
            }
        }
        self.display_rows = cleaned_rows;

        if self.display_rows.is_empty() {
            self.state.select(None);
        } else {
            self.state.select(Some(0));
        }

        self.status_message = Some((
            format!("Successfully deleted {} items.", success_count),
            std::time::Instant::now()
        ));
        self.confirming_delete = false;
        Ok(())
    }

    fn get_selected_results(&self) -> Vec<DiscoveryResult> {
        self.display_rows.iter()
            .filter_map(|row| match row {
                DisplayRow::Item(r, true) => Some(r.clone()),
                _ => None,
            })
            .collect()
    }

    fn get_total_selected_size(&self) -> u64 {
        self.display_rows.iter()
            .filter_map(|row| match row {
                DisplayRow::Item(r, true) => Some(r.size),
                _ => None,
            })
            .sum()
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    let root_path = &args.path;

    println!("Scanning for developer clutter...");
    
    let pb = ProgressBar::new_spinner();
    pb.set_style(ProgressStyle::default_spinner()
        .template("{spinner:.green} [{elapsed_precise}] {msg}")?);
    pb.enable_steady_tick(Duration::from_millis(100));

    let cleaners: Vec<Box<dyn Cleaner>> = vec![
        Box::new(NodeCleaner),
        Box::new(RustCleaner),
        Box::new(XcodeCleaner),
        Box::new(CargoCacheCleaner),
    ];

    let mut all_results: Vec<DiscoveryResult> = Vec::new();

    if !args.skip_global {
        pb.set_message("Checking global system paths...");
        for cleaner in &cleaners {
            let results = cleaner.global_discovery();
            for result in results {
                if filter_result(&result, &args) {
                    all_results.push(result);
                }
            }
        }
    }

    pb.set_message("Walking filesystem...");
    let walker = WalkBuilder::new(root_path)
        .hidden(true)
        .git_ignore(true)
        .build();

    for entry in walker {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                if let Some(io_err) = e.io_error() {
                    if io_err.kind() == std::io::ErrorKind::PermissionDenied { continue; }
                }
                continue;
            }
        };

        if entry.file_type().map_or(false, |ft| ft.is_dir()) {
            let path = entry.path();
            pb.set_message(format!("Scanning: {}", path.display()));
            
            // System-level ignore list
            let path_str = path.to_string_lossy();
            if path_str.contains("/Library") || 
               path_str.contains("/Volumes") || 
               path_str.contains("/System") ||
               path_str.contains("/dev") ||
               path_str.contains("/proc") ||
               path_str.contains("/sys") {
                continue;
            }

            if path.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.') && c.as_os_str() != ".") {
                continue;
            }

            for cleaner in &cleaners {
                let results = cleaner.probe(path);
                for result in results {
                    if filter_result(&result, &args) {
                        if !all_results.iter().any(|r| r.path == result.path) {
                            all_results.push(result);
                        }
                    }
                }
            }
        }
    }

    pb.finish_and_clear();

    if all_results.is_empty() {
        println!("No reclaimable space found.");
        return Ok(());
    }

    if args.delete {
        perform_deletion(all_results)?;
    } else {
        run_tui(all_results, root_path)?;
    }

    Ok(())
}

fn filter_result(result: &DiscoveryResult, args: &Args) -> bool {
    if !args.all && result.size < MIN_SIZE_THRESHOLD { return false; }
    if let Some(days) = args.days {
        if let Some(accessed) = result.last_accessed {
            let duration = Utc::now().signed_duration_since(accessed);
            if duration.num_days() < days as i64 { return false; }
        }
    }
    true
}

fn perform_deletion(results: Vec<DiscoveryResult>) -> Result<()> {
    println!("\nDELETING FILES...");
    for result in results {
        if result.path.exists() {
            if result.path.is_dir() { std::fs::remove_dir_all(&result.path)?; }
            else { std::fs::remove_file(&result.path)?; }
            println!("Deleted: {}", result.path.display());
        }
    }
    Ok(())
}

fn style_path(path: &Path) -> Line {
    let path_str = path.to_string_lossy();
    let components: Vec<_> = path.components().collect();
    if components.len() < 2 { return Line::from(Span::raw(path_str.to_string())); }

    let project_idx = if components.len() >= 2 { components.len() - 2 } else { 0 };
    let mut spans = Vec::new();
    for (i, comp) in components.iter().enumerate() {
        let s = comp.as_os_str().to_string_lossy();
        if i == project_idx {
            spans.push(Span::styled(s.to_string(), Style::default().fg(Color::White).add_modifier(Modifier::BOLD)));
        } else {
            spans.push(Span::styled(s.to_string(), Style::default().fg(Color::DarkGray)));
        }
        if i < components.len() - 1 { spans.push(Span::styled("/", Style::default().fg(Color::DarkGray))); }
    }
    Line::from(spans)
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

fn run_tui(results: Vec<DiscoveryResult>, root_path: &Path) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(results, root_path);

    loop {
        terminal.draw(|f| {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(3), Constraint::Length(4), Constraint::Length(1)])
                .split(f.area());

            let rows = app.display_rows.iter().enumerate().map(|(i, row)| {
                let is_selected = app.state.selected() == Some(i);
                match row {
                    DisplayRow::Header(title) => {
                        let style = if is_selected {
                            Style::default().bg(Color::Rgb(60, 60, 60)).fg(Color::White).add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().bg(Color::Rgb(30, 30, 30)).fg(Color::Yellow).add_modifier(Modifier::BOLD)
                        };
                        Row::new(vec![
                            Cell::from(""),
                            Cell::from(title.clone()).style(style),
                            Cell::from(""),
                            Cell::from(""),
                            Cell::from(""),
                        ]).style(Style::default().bg(Color::Rgb(30, 30, 30)))
                    }
                    DisplayRow::Item(r, selected) => {
                        let selected_mark = if *selected { "[x]" } else { "[ ]" };
                        let risk_color = r.risk_level.to_color();
                        let stale = r.last_accessed
                            .map(|t| format!("{}d", Utc::now().signed_duration_since(t).num_days()))
                            .unwrap_or_else(|| "N/A".to_string());
                        
                        Row::new(vec![
                            Cell::from(selected_mark),
                            Cell::from(style_path(&r.path)),
                            Cell::from(human_bytes(r.size as f64)).style(Style::default().fg(Color::Cyan)),
                            Cell::from(r.risk_level.to_string()).style(Style::default().fg(risk_color)),
                            Cell::from(stale),
                        ])
                    }
                }
            });

            let table = Table::new(rows, [
                    Constraint::Length(4),
                    Constraint::Min(10),
                    Constraint::Length(12),
                    Constraint::Length(10),
                    Constraint::Length(8),
                ])
                .header(Row::new(vec!["Sel", "Path", "Size", "Risk", "Stale"])
                    .style(Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)))
                .block(Block::default().borders(Borders::ALL).title(" devdiskclean | Space: toggle | Enter: delete | q: quit "))
                .highlight_style(Style::default().bg(Color::Rgb(50, 50, 50)));
            
            f.render_stateful_widget(table, chunks[0], &mut app.state);

            if let Some(i) = app.state.selected() {
                match &app.display_rows[i] {
                    DisplayRow::Item(r, _) => {
                        let details = Line::from(vec![
                            Span::styled("Risk: ", Style::default().add_modifier(Modifier::BOLD)),
                            Span::styled(r.risk_level.to_string(), Style::default().fg(r.risk_level.to_color())),
                            Span::raw(format!(" - {} ", r.risk_justification)),
                            Span::styled(" | Category: ", Style::default().add_modifier(Modifier::BOLD)),
                            Span::raw(format!("{}", r.category)),
                        ]);
                        f.render_widget(Paragraph::new(details).block(Block::default().borders(Borders::LEFT | Borders::RIGHT | Borders::BOTTOM).title(" Selection Insights ")), chunks[1]);
                    }
                    DisplayRow::Header(title) => {
                        let hint = if title.contains("HIGH RISK") {
                            "High Risk items must be selected individually for safety."
                        } else {
                            "Press SPACE to toggle all items in this section."
                        };
                        f.render_widget(Paragraph::new(hint).block(Block::default().borders(Borders::LEFT | Borders::RIGHT | Borders::BOTTOM).title(" Section Hint ")), chunks[1]);
                    }
                }
            }

            let free_str = app.disk_free.map(|s| format!(" | Disk Free: {}", human_bytes(s as f64))).unwrap_or_default();
            let footer_text = if let Some((msg, time)) = &app.status_message {
                if time.elapsed() < Duration::from_secs(3) {
                    msg.clone()
                } else {
                    format!(" Found: {} | Selected for deletion: {}{}", 
                        app.display_rows.iter().filter(|r| matches!(r, DisplayRow::Item(_, _))).count(),
                        human_bytes(app.get_total_selected_size() as f64),
                        free_str
                    )
                }
            } else {
                format!(" Found: {} | Selected for deletion: {}{}", 
                    app.display_rows.iter().filter(|r| matches!(r, DisplayRow::Item(_, _))).count(),
                    human_bytes(app.get_total_selected_size() as f64),
                    free_str
                )
            };
            
            f.render_widget(Paragraph::new(footer_text).style(Style::default().bg(Color::Blue).fg(Color::White)), chunks[2]);

            if app.confirming_delete {
                let area = centered_rect(60, 20, f.area());
                f.render_widget(Clear, area);
                let block = Block::default().title(" Confirm Deletion ").borders(Borders::ALL).border_style(Style::default().fg(Color::Red));
                let count = app.get_selected_results().len();
                let size = human_bytes(app.get_total_selected_size() as f64);
                let text = format!("\n  Are you sure you want to delete {} items?\n  Total space to reclaim: {}\n\n  [y] Yes, Delete  |  [n] No, Cancel", count, size);
                f.render_widget(Paragraph::new(text).block(block).alignment(ratatui::layout::Alignment::Center), area);
            }
        })?;

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                if app.confirming_delete {
                    match key.code {
                        KeyCode::Char('y') | KeyCode::Char('Y') => {
                            app.delete_selected()?;
                            if app.display_rows.is_empty() { break; }
                        }
                        KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                            app.confirming_delete = false;
                        }
                        _ => {}
                    }
                } else {
                    match key.code {
                        KeyCode::Char('q') => break,
                        KeyCode::Up => app.previous(),
                        KeyCode::Down => app.next(),
                        KeyCode::PageUp => app.page_up(),
                        KeyCode::PageDown => app.page_down(),
                        KeyCode::Char(' ') => app.toggle(),
                        KeyCode::Enter => {
                            if !app.get_selected_results().is_empty() {
                                app.confirming_delete = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    Ok(())
}
