use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use human_bytes::human_bytes;
use indicatif::{ProgressBar, ProgressStyle};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table};

use devdiskclean::app::{App, DeletionState, DisplayRow, disk_free_for};
use devdiskclean::cleaners::Cleaner;
use devdiskclean::models::{DiscoveryResult, RiskLevel};
use devdiskclean::output::{Action, DeletionSummary, Report};
use devdiskclean::scan::ScanOptions;
use devdiskclean::utils::DeletionMsg;
use devdiskclean::{cleaners, scan};

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// The directories to scan for projects
    #[arg(short, long, default_value = ".", num_args = 1..)]
    paths: Vec<PathBuf>,

    /// Skip global system-level checks (Xcode, package caches, etc.)
    #[arg(long, default_value_t = false)]
    skip_global: bool,

    /// Only suggest items whose newest file is at least this many days old.
    /// Items with no timestamp (e.g. docker) are excluded when this is set.
    #[arg(short, long)]
    days: Option<u64>,

    /// Show small items (less than 1MB)
    #[arg(short, long, default_value_t = false)]
    all: bool,

    /// Non-interactive mode: delete project-specific clutter found in scanned paths.
    /// Without --yes this prints what would be deleted and exits.
    #[arg(long, default_value_t = false)]
    delete: bool,

    /// Non-interactive mode: delete global system-level clutter (Xcode, caches, etc.)
    /// Without --yes this prints what would be deleted and exits.
    #[arg(long, default_value_t = false)]
    delete_globals: bool,

    /// Actually perform non-interactive deletion (otherwise it is a dry run)
    #[arg(long, default_value_t = false)]
    yes: bool,

    /// Allow High risk items to be deleted non-interactively
    #[arg(long, default_value_t = false)]
    force_risk: bool,

    /// Emit machine-readable JSON instead of the interactive UI
    #[arg(long, default_value_t = false)]
    json: bool,
}

impl Args {
    fn scan_options(&self) -> ScanOptions {
        ScanOptions {
            skip_global: self.skip_global,
            days: self.days,
            all: self.all,
        }
    }
}

fn main() -> Result<()> {
    let args = Args::parse();

    if !args.json {
        println!("Scanning for developer clutter...");
    }

    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::default_spinner().template("{spinner:.green} [{elapsed_precise}] {msg}")?,
    );
    pb.enable_steady_tick(Duration::from_millis(100));

    let cleaners = cleaners::all();
    let all_results = scan::scan(&args.paths, &cleaners, &args.scan_options(), |message| {
        pb.set_message(message.to_string())
    });
    pb.finish_and_clear();

    if args.json {
        return run_json(all_results, &args, &cleaners);
    }

    if all_results.is_empty() {
        println!("No reclaimable space found.");
        return Ok(());
    }

    if args.delete || args.delete_globals {
        return run_non_interactive(all_results, &args, &cleaners);
    }

    let ref_path = args
        .paths
        .first()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("."));
    run_tui(all_results, &ref_path, cleaners)
}

/// Splits the discovered items into what the user asked to delete and what was
/// held back because it is High risk.
fn select_for_deletion(
    all: &[DiscoveryResult],
    args: &Args,
) -> (Vec<DiscoveryResult>, Vec<DiscoveryResult>) {
    let mut selected: Vec<DiscoveryResult> = Vec::new();
    if args.delete {
        selected.extend(all.iter().filter(|r| !r.is_global).cloned());
    }
    if args.delete_globals {
        selected.extend(all.iter().filter(|r| r.is_global).cloned());
    }

    if args.force_risk {
        return (selected, Vec::new());
    }

    let mut held_back = Vec::new();
    selected.retain(|result| {
        if result.risk_level == RiskLevel::High {
            held_back.push(result.clone());
            false
        } else {
            true
        }
    });
    (selected, held_back)
}

fn location_of(result: &DiscoveryResult, cleaners: &[Arc<dyn Cleaner>]) -> String {
    cleaners
        .iter()
        .find(|c| c.id() == result.cleaner_id)
        .map(|c| {
            c.format_location(result)
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .unwrap_or_else(|| result.target.key())
}

fn print_selection(
    to_delete: &[DiscoveryResult],
    held_back: &[DiscoveryResult],
    cleaners: &[Arc<dyn Cleaner>],
) {
    let total_size: u64 = to_delete.iter().map(|r| r.size).sum();
    println!(
        "{} item(s), {} reclaimable:",
        to_delete.len(),
        human_bytes(total_size as f64)
    );
    for result in to_delete {
        println!(
            "  [{}] {} ({}, {})",
            result.risk_level,
            location_of(result, cleaners),
            human_bytes(result.size as f64),
            result.cleaner_id
        );
    }

    if !held_back.is_empty() {
        println!(
            "\n{} High risk item(s) were skipped (use --force-risk to include):",
            held_back.len()
        );
        for result in held_back {
            println!("  [!] {} - {}", result.target, result.risk_justification);
        }
    }
}

/// Runs a deletion batch to completion and collects the outcome.
fn delete_now(results: Vec<DiscoveryResult>, cleaners: &[Arc<dyn Cleaner>]) -> DeletionSummary {
    let total = results.len();
    let (tx, rx) = mpsc::channel();
    perform_deletion(results, cleaners, &tx);
    drop(tx);

    let mut state = DeletionState::new(rx, total);
    state.drain();

    let mut succeeded: Vec<String> = state.succeeded.into_iter().collect();
    succeeded.sort();

    DeletionSummary {
        files_deleted: state.files_deleted,
        reclaimed_bytes: state.bytes_reclaimed,
        succeeded,
        failures: state.failures,
    }
}

fn run_non_interactive(
    all_results: Vec<DiscoveryResult>,
    args: &Args,
    cleaners: &[Arc<dyn Cleaner>],
) -> Result<()> {
    let (to_delete, held_back) = select_for_deletion(&all_results, args);

    if to_delete.is_empty() && held_back.is_empty() {
        println!("No items found matching the deletion criteria.");
        return Ok(());
    }

    print_selection(&to_delete, &held_back, cleaners);

    if !args.yes {
        println!("\nDry run. Re-run with --yes to delete the items above.");
        return Ok(());
    }

    if to_delete.is_empty() {
        println!("\nNothing left to delete.");
        return Ok(());
    }

    println!("\nProceeding with deletion...");
    let summary = delete_now(to_delete, cleaners);

    println!("\n✨ Cleanup Summary:");
    println!("-------------------------------------------");
    println!(
        "Total Reclaimed:  {}",
        human_bytes(summary.reclaimed_bytes as f64)
    );
    println!("Files Deleted:    {}", summary.files_deleted);
    if !summary.failures.is_empty() {
        println!("Failed items:     {}", summary.failures.len());
        for (key, error) in &summary.failures {
            println!("  [!] {}: {}", key, error);
        }
    }
    println!("-------------------------------------------\n");

    Ok(())
}

/// `--json`: everything goes to stdout as a single document, nothing else.
fn run_json(
    all_results: Vec<DiscoveryResult>,
    args: &Args,
    cleaners: &[Arc<dyn Cleaner>],
) -> Result<()> {
    let wants_delete = args.delete || args.delete_globals;
    let action = if !wants_delete {
        Action::Scan
    } else if !args.yes {
        Action::DryRun
    } else {
        Action::Delete
    };

    let (to_delete, held_back) = if wants_delete {
        select_for_deletion(&all_results, args)
    } else {
        (Vec::new(), Vec::new())
    };

    let deletion = if action == Action::Delete && !to_delete.is_empty() {
        Some(delete_now(to_delete.clone(), cleaners))
    } else {
        None
    };

    let report = Report {
        action,
        results: &all_results,
        scanned_paths: &args.paths,
        disk_free_bytes: args.paths.first().and_then(|path| disk_free_for(path)),
        selection: wants_delete.then_some(to_delete.as_slice()),
        held_back: &held_back,
        deletion: deletion.as_ref(),
    };

    println!("{}", report.to_string_pretty());
    Ok(())
}

/// Runs the cleaners registered for a batch of results, reporting per item.
fn perform_deletion(
    results: Vec<DiscoveryResult>,
    cleaners: &[Arc<dyn Cleaner>],
    tx: &Sender<DeletionMsg>,
) {
    for result in results {
        let key = result.target.key();
        let outcome = match cleaners.iter().find(|c| c.id() == result.cleaner_id) {
            Some(cleaner) => cleaner
                .delete(&result.target, tx)
                .map_err(|e| e.to_string()),
            None => Err(format!("no cleaner registered for '{}'", result.cleaner_id)),
        };
        let _ = tx.send(DeletionMsg::ItemFinished {
            key,
            result: outcome,
        });
    }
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

/// Restores the terminal on every exit path, including errors and panics
/// (TRACKING.md B7).
struct TerminalSession;

impl TerminalSession {
    fn enter() -> Result<Self> {
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen)?;
        Ok(Self)
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
    }
}

fn run_tui(
    results: Vec<DiscoveryResult>,
    root_path: &std::path::Path,
    cleaners: Vec<Arc<dyn Cleaner>>,
) -> Result<()> {
    let session = TerminalSession::enter()?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;
    let mut app = App::new(results, root_path, cleaners);

    loop {
        // Drain deletion progress. A disconnected channel means the worker is
        // gone; treat whatever arrived so far as final (TRACKING.md B6).
        if let Some(mut del) = app.deleting.take() {
            if del.drain() {
                app.finish_deletion(del);
            } else {
                app.deleting = Some(del);
            }
        }

        app.refresh_disk_free_if_stale();

        terminal.draw(|f| {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Min(3),
                    Constraint::Length(4),
                    Constraint::Length(1),
                ])
                .split(f.area());

            let rows = app.display_rows.iter().enumerate().map(|(i, row)| {
                let is_selected = app.state.selected() == Some(i);
                match row {
                    DisplayRow::Header(title) => {
                        let style = if is_selected {
                            Style::default()
                                .bg(Color::Rgb(60, 60, 60))
                                .fg(Color::White)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default()
                                .bg(Color::Rgb(30, 30, 30))
                                .fg(Color::Yellow)
                                .add_modifier(Modifier::BOLD)
                        };
                        Row::new(vec![
                            Cell::from(""),
                            Cell::from(title.clone()).style(style),
                            Cell::from(""),
                            Cell::from(""),
                            Cell::from(""),
                        ])
                        .style(Style::default().bg(Color::Rgb(30, 30, 30)))
                    }
                    DisplayRow::Item(r, selected) => {
                        let selected_mark = if *selected { "[x]" } else { "[ ]" };
                        let risk_color = r.risk_level.to_color();
                        let stale = r
                            .last_modified
                            .map(|t| {
                                format!(
                                    "{}d",
                                    chrono::Utc::now().signed_duration_since(t).num_days()
                                )
                            })
                            .unwrap_or_else(|| "N/A".to_string());
                        let location_line = app
                            .cleaners
                            .iter()
                            .find(|c| c.id() == r.cleaner_id)
                            .map(|c| c.format_location(r))
                            .unwrap_or_else(|| Line::from(r.target.key()));

                        Row::new(vec![
                            Cell::from(selected_mark),
                            Cell::from(location_line),
                            Cell::from(human_bytes(r.size as f64))
                                .style(Style::default().fg(Color::Cyan)),
                            Cell::from(r.risk_level.to_string())
                                .style(Style::default().fg(risk_color)),
                            Cell::from(stale),
                        ])
                    }
                }
            });

            let table = Table::new(
                rows,
                [
                    Constraint::Length(4),
                    Constraint::Min(10),
                    Constraint::Length(12),
                    Constraint::Length(10),
                    Constraint::Length(8),
                ],
            )
            .header(
                Row::new(vec!["Sel", "Location", "Size", "Risk", "Stale"])
                    .style(Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            )
            .block(Block::default().borders(Borders::ALL).title(
                " devdiskclean | Space: toggle | Enter: delete | q: quit ",
            ))
            .row_highlight_style(Style::default().bg(Color::Rgb(50, 50, 50)));
            f.render_stateful_widget(table, chunks[0], &mut app.state);

            if let Some(i) = app.state.selected() {
                match app.display_rows.get(i) {
                    Some(DisplayRow::Item(r, _)) => {
                        let cleaner_desc = app
                            .cleaners
                            .iter()
                            .find(|c| c.id() == r.cleaner_id)
                            .map(|c| c.description().to_string())
                            .unwrap_or_default();
                        let details = vec![
                            Line::from(vec![
                                Span::styled(
                                    "Risk: ",
                                    Style::default().add_modifier(Modifier::BOLD),
                                ),
                                Span::styled(
                                    r.risk_level.to_string(),
                                    Style::default().fg(r.risk_level.to_color()),
                                ),
                                Span::raw(format!(" - {} ", r.risk_justification)),
                            ]),
                            Line::from(vec![
                                Span::styled(
                                    "Category: ",
                                    Style::default().add_modifier(Modifier::BOLD),
                                ),
                                Span::raw(r.category.to_string()),
                                Span::styled(
                                    " | Cleaner: ",
                                    Style::default().add_modifier(Modifier::BOLD),
                                ),
                                Span::raw(cleaner_desc),
                            ]),
                        ];
                        f.render_widget(
                            Paragraph::new(details).block(
                                Block::default()
                                    .borders(Borders::LEFT | Borders::RIGHT | Borders::BOTTOM)
                                    .title(" Selection Insights "),
                            ),
                            chunks[1],
                        );
                    }
                    Some(DisplayRow::Header(title)) => {
                        let hint = if title.contains("HIGH RISK") {
                            "High Risk items must be selected individually for safety."
                        } else {
                            "Press SPACE to toggle all items in this section."
                        };
                        f.render_widget(
                            Paragraph::new(hint).block(
                                Block::default()
                                    .borders(Borders::LEFT | Borders::RIGHT | Borders::BOTTOM)
                                    .title(" Section Hint "),
                            ),
                            chunks[1],
                        );
                    }
                    None => {}
                }
            }

            f.render_widget(
                Paragraph::new(app.footer_text())
                    .style(Style::default().bg(Color::Blue).fg(Color::White)),
                chunks[2],
            );

            if app.confirming_delete {
                let area = centered_rect(60, 20, f.area());
                f.render_widget(Clear, area);
                let block = Block::default()
                    .title(" Confirm Deletion ")
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(Color::Red));
                let count = app.selected_results().len();
                let size = human_bytes(app.get_total_selected_size() as f64);
                let text = format!(
                    "\n  Are you sure you want to delete {} items?\n  Total space to reclaim: {}\n\n  [y] Yes, Delete  |  [n] No, Cancel",
                    count, size
                );
                f.render_widget(
                    Paragraph::new(text)
                        .block(block)
                        .alignment(Alignment::Center),
                    area,
                );
            }

            if let Some(ref del) = app.deleting {
                let area = centered_rect(60, 20, f.area());
                f.render_widget(Clear, area);
                let block = Block::default()
                    .title(" Deleting... ")
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(Color::Cyan));
                let text = format!(
                    "\n  Items: {} / {}\n  Files: {}\n  Reclaimed: {}\n  Failed: {}\n\n  Please wait...",
                    del.items_done,
                    del.total_to_delete,
                    del.files_deleted,
                    human_bytes(del.bytes_reclaimed as f64),
                    del.failures.len()
                );
                f.render_widget(
                    Paragraph::new(text)
                        .block(block)
                        .alignment(Alignment::Center),
                    area,
                );
            }
        })?;

        if !event::poll(Duration::from_millis(50))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c')) {
            break;
        }

        if app.confirming_delete {
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    let to_delete = app.selected_results();
                    let (tx, rx) = mpsc::channel();
                    app.deleting = Some(DeletionState::new(rx, to_delete.len()));
                    app.confirming_delete = false;
                    let thread_cleaners = app.cleaners.clone();
                    std::thread::spawn(move || {
                        perform_deletion(to_delete, &thread_cleaners, &tx);
                    });
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    app.confirming_delete = false;
                }
                _ => {}
            }
        } else if app.deleting.is_none() {
            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => break,
                KeyCode::Up => app.previous(),
                KeyCode::Down => app.next(),
                KeyCode::PageUp => app.page_up(),
                KeyCode::PageDown => app.page_down(),
                KeyCode::Char(' ') => app.toggle(),
                KeyCode::Enter if app.get_total_selected_size() > 0 => {
                    app.confirming_delete = true;
                }
                _ => {}
            }
        }
    }

    let reclaimed = app.session_reclaimed_bytes;
    let files = app.session_files_deleted;
    let remaining = app.get_total_remaining_size();
    let failures = std::mem::take(&mut app.session_failures);

    // Leave the alternate screen before printing.
    drop(terminal);
    drop(session);

    if reclaimed > 0 {
        println!("\n✨ Cleanup Summary:");
        println!("-------------------------------------------");
        println!("Total Reclaimed:  {}", human_bytes(reclaimed as f64));
        println!("Files Deleted:    {}", files);
        println!("Remaining Clutter: {}", human_bytes(remaining as f64));

        if let Some(free) = disk_free_for(root_path) {
            println!("Current Disk Free: {}", human_bytes(free as f64));
        }
        if !failures.is_empty() {
            println!("Failed items:     {}", failures.len());
            for (key, error) in &failures {
                println!("  [!] {}: {}", key, error);
            }
        }
        println!("-------------------------------------------\n");
    } else if !failures.is_empty() {
        println!("\n{} item(s) could not be deleted:", failures.len());
        for (key, error) in &failures {
            println!("  [!] {}: {}", key, error);
        }
    }

    Ok(())
}
