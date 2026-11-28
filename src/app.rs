//! Application state for the interactive UI.
//!
//! Deliberately free of rendering code so the selection/deletion logic can be
//! tested without a terminal.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use chrono::Utc;
use human_bytes::human_bytes;
use ratatui::widgets::TableState;
use sysinfo::Disks;

use crate::cleaners::Cleaner;
use crate::input::{Action, Mode};
use crate::models::{DiscoveryResult, RiskLevel};
use crate::utils::DeletionMsg;

pub const BIG_WIN_THRESHOLD: u64 = 250_000_000; // 250MB
pub const STALE_THRESHOLD_DAYS: i64 = 30;
pub const DISK_FREE_REFRESH: Duration = Duration::from_secs(2);
pub const STATUS_MESSAGE_TTL: Duration = Duration::from_secs(3);

/// Work the event loop still has to perform after a key action was applied.
#[derive(Debug)]
pub enum Effect {
    None,
    Quit,
    StartDeletion(Vec<DiscoveryResult>),
}

#[derive(Clone)]
pub enum DisplayRow {
    Header(String),
    Item(DiscoveryResult, bool), // Result, is_selected
}

pub struct DeletionState {
    pub rx: Receiver<DeletionMsg>,
    pub files_deleted: usize,
    pub bytes_reclaimed: u64,
    pub total_to_delete: usize,
    pub items_done: usize,
    pub succeeded: HashSet<String>,
    pub failures: Vec<(String, String)>,
}

impl DeletionState {
    pub fn new(rx: Receiver<DeletionMsg>, total_to_delete: usize) -> Self {
        Self {
            rx,
            files_deleted: 0,
            bytes_reclaimed: 0,
            total_to_delete,
            items_done: 0,
            succeeded: HashSet::new(),
            failures: Vec::new(),
        }
    }

    /// Records one item outcome. Returns true when every item has reported.
    pub fn record(&mut self, key: String, outcome: Result<(), String>) -> bool {
        self.items_done += 1;
        match outcome {
            Ok(()) => {
                self.succeeded.insert(key);
            }
            Err(error) => self.failures.push((key, error)),
        }
        self.items_done >= self.total_to_delete
    }

    /// Drains pending messages. Returns true when the batch is finished: every
    /// item reported, or the worker vanished.
    pub fn drain(&mut self) -> bool {
        loop {
            match self.rx.try_recv() {
                Ok(DeletionMsg::Progress { files, bytes }) => self.add_progress(files, bytes),
                Ok(DeletionMsg::ItemFinished { key, result }) => {
                    self.record(key, result);
                }
                Err(TryRecvError::Empty) => return self.items_done >= self.total_to_delete,
                Err(TryRecvError::Disconnected) => return true,
            }
        }
    }

    pub fn add_progress(&mut self, files: usize, bytes: u64) {
        self.files_deleted += files;
        self.bytes_reclaimed += bytes;
    }
}

pub struct App {
    pub display_rows: Vec<DisplayRow>,
    pub state: TableState,
    pub confirming_delete: bool,
    pub deleting: Option<DeletionState>,
    pub status_message: Option<(String, Instant)>,
    pub disk_path: PathBuf,
    pub disk_free: Option<u64>,
    disk_free_at: Instant,
    pub cleaners: Vec<Arc<dyn Cleaner>>,
    pub session_reclaimed_bytes: u64,
    pub session_files_deleted: usize,
    pub session_failures: Vec<(String, String)>,
}

pub fn disk_free_for(path: &Path) -> Option<u64> {
    let disks = Disks::new_with_refreshed_list();
    let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    disks
        .iter()
        .filter(|disk| abs.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len())
        .map(|disk| disk.available_space())
}

/// Groups results into the sections shown in the table: risk first, then size,
/// then staleness.
pub fn group_results(results: Vec<DiscoveryResult>) -> Vec<DisplayRow> {
    let mut high_risk = Vec::new();
    let mut big_wins = Vec::new();
    let mut old = Vec::new();
    let mut general = Vec::new();

    for result in results {
        let stale_days = result
            .last_modified
            .map(|t| Utc::now().signed_duration_since(t).num_days())
            .unwrap_or(0);

        if result.risk_level == RiskLevel::High {
            high_risk.push(result);
        } else if result.size >= BIG_WIN_THRESHOLD {
            big_wins.push(result);
        } else if stale_days >= STALE_THRESHOLD_DAYS {
            old.push(result);
        } else {
            general.push(result);
        }
    }

    let sort_size = |a: &DiscoveryResult, b: &DiscoveryResult| b.size.cmp(&a.size);
    for group in [&mut high_risk, &mut big_wins, &mut old, &mut general] {
        group.sort_by(sort_size);
    }

    let mut rows = Vec::new();
    for (title, group) in [
        ("⚠️  HIGH RISK (Manual Selection Required)", high_risk),
        ("💰 BIG WINS (> 250MB)", big_wins),
        ("📅 OLD & STALE (> 30 Days)", old),
        ("📁 GENERAL CLUTTER", general),
    ] {
        if group.is_empty() {
            continue;
        }
        rows.push(DisplayRow::Header(title.to_string()));
        for result in group {
            rows.push(DisplayRow::Item(result, false));
        }
    }
    rows
}

impl App {
    pub fn new(
        results: Vec<DiscoveryResult>,
        root_path: &Path,
        cleaners: Vec<Arc<dyn Cleaner>>,
    ) -> App {
        let display_rows = group_results(results);
        let mut state = TableState::default();
        if !display_rows.is_empty() {
            state.select(Some(0));
        }

        App {
            display_rows,
            state,
            confirming_delete: false,
            deleting: None,
            status_message: None,
            disk_path: root_path.to_path_buf(),
            disk_free: disk_free_for(root_path),
            disk_free_at: Instant::now(),
            cleaners,
            session_reclaimed_bytes: 0,
            session_files_deleted: 0,
            session_failures: Vec::new(),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.confirming_delete || self.deleting.is_some()
    }

    pub fn refresh_disk_free_if_stale(&mut self) {
        if self.disk_free_at.elapsed() >= DISK_FREE_REFRESH {
            self.disk_free = disk_free_for(&self.disk_path);
            self.disk_free_at = Instant::now();
        }
    }

    pub fn mode(&self) -> Mode {
        if self.confirming_delete {
            Mode::Confirming
        } else if self.deleting.is_some() {
            Mode::Deleting
        } else {
            Mode::Normal
        }
    }

    /// Applies a mapped key action. Returns anything the caller still has to do
    /// (spawning the deletion worker, leaving the loop).
    pub fn apply(&mut self, action: Action) -> Effect {
        match action {
            Action::Quit => Effect::Quit,
            Action::MoveNext => {
                self.next();
                Effect::None
            }
            Action::MovePrevious => {
                self.previous();
                Effect::None
            }
            Action::PageNext => {
                self.page_down();
                Effect::None
            }
            Action::PagePrevious => {
                self.page_up();
                Effect::None
            }
            Action::Toggle => {
                self.toggle();
                Effect::None
            }
            Action::RequestDelete => {
                if self.get_total_selected_size() > 0 {
                    self.confirming_delete = true;
                }
                Effect::None
            }
            Action::ConfirmDelete => {
                if !self.confirming_delete {
                    return Effect::None;
                }
                self.confirming_delete = false;
                let items = self.selected_results();
                if items.is_empty() {
                    Effect::None
                } else {
                    Effect::StartDeletion(items)
                }
            }
            Action::CancelDelete => {
                self.confirming_delete = false;
                Effect::None
            }
            Action::Ignore => Effect::None,
        }
    }

    pub fn next(&mut self) {
        if self.is_busy() || self.display_rows.is_empty() {
            return;
        }
        let last = self.display_rows.len() - 1;
        let i = match self.state.selected() {
            Some(i) => (i + 1).min(last),
            None => 0,
        };
        self.state.select(Some(i));
    }

    pub fn previous(&mut self) {
        if self.is_busy() || self.display_rows.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.state.select(Some(i));
    }

    pub fn page_down(&mut self) {
        if self.is_busy() || self.display_rows.is_empty() {
            return;
        }
        let last = self.display_rows.len() - 1;
        let i = match self.state.selected() {
            Some(i) => i.saturating_add(10).min(last),
            None => 0,
        };
        self.state.select(Some(i));
    }

    pub fn page_up(&mut self) {
        if self.is_busy() || self.display_rows.is_empty() {
            return;
        }
        let i = match self.state.selected() {
            Some(i) => i.saturating_sub(10),
            None => 0,
        };
        self.state.select(Some(i));
    }

    pub fn toggle(&mut self) {
        if self.is_busy() {
            return;
        }
        let Some(i) = self.state.selected() else {
            return;
        };
        if i >= self.display_rows.len() {
            return;
        }
        match &mut self.display_rows[i] {
            DisplayRow::Item(_, selected) => *selected = !*selected,
            DisplayRow::Header(title) => {
                if title.contains("HIGH RISK") {
                    return;
                }
                let mut item_indices = Vec::new();
                for j in (i + 1)..self.display_rows.len() {
                    match &self.display_rows[j] {
                        DisplayRow::Item(_, _) => item_indices.push(j),
                        DisplayRow::Header(_) => break,
                    }
                }
                if item_indices.is_empty() {
                    return;
                }
                let any_unselected = item_indices
                    .iter()
                    .any(|&idx| matches!(&self.display_rows[idx], DisplayRow::Item(_, false)));
                for idx in item_indices {
                    if let DisplayRow::Item(_, s) = &mut self.display_rows[idx] {
                        *s = any_unselected;
                    }
                }
            }
        }
    }

    pub fn get_total_selected_size(&self) -> u64 {
        self.display_rows
            .iter()
            .filter_map(|row| match row {
                DisplayRow::Item(r, true) => Some(r.size),
                _ => None,
            })
            .sum()
    }

    pub fn get_total_remaining_size(&self) -> u64 {
        self.display_rows
            .iter()
            .filter_map(|row| match row {
                DisplayRow::Item(r, _) => Some(r.size),
                _ => None,
            })
            .sum()
    }

    pub fn selected_results(&self) -> Vec<DiscoveryResult> {
        self.display_rows
            .iter()
            .filter_map(|row| match row {
                DisplayRow::Item(r, true) => Some(r.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn footer_text(&self) -> String {
        if let Some((message, time)) = &self.status_message
            && time.elapsed() < STATUS_MESSAGE_TTL
        {
            return message.clone();
        }
        let free = self
            .disk_free
            .map(|s| format!(" | Disk Free: {}", human_bytes(s as f64)))
            .unwrap_or_default();
        format!(
            " Found: {} | Selected for deletion: {}{}",
            self.item_count(),
            human_bytes(self.get_total_selected_size() as f64),
            free
        )
    }

    pub fn item_count(&self) -> usize {
        self.display_rows
            .iter()
            .filter(|row| matches!(row, DisplayRow::Item(_, _)))
            .count()
    }

    /// Applies a finished deletion: only successfully removed rows disappear, so
    /// a failure stays visible instead of looking like a win (TRACKING.md C5).
    pub fn finish_deletion(&mut self, del: DeletionState) {
        self.session_reclaimed_bytes += del.bytes_reclaimed;
        self.session_files_deleted += del.files_deleted;

        let failed_keys: HashSet<String> =
            del.failures.iter().map(|(key, _)| key.clone()).collect();

        self.display_rows.retain(|row| match row {
            DisplayRow::Item(r, _) => !del.succeeded.contains(&r.target.key()),
            DisplayRow::Header(_) => true,
        });

        // Drop headers whose section is now empty.
        let mut cleaned = Vec::new();
        for i in 0..self.display_rows.len() {
            match &self.display_rows[i] {
                DisplayRow::Header(_) => {
                    let has_items =
                        matches!(self.display_rows.get(i + 1), Some(DisplayRow::Item(_, _)));
                    if has_items {
                        cleaned.push(self.display_rows[i].clone());
                    }
                }
                item => cleaned.push(item.clone()),
            }
        }
        self.display_rows = cleaned;

        // Deselect failures so they are not accidentally retried in a batch.
        for row in self.display_rows.iter_mut() {
            if let DisplayRow::Item(r, selected) = row
                && failed_keys.contains(&r.target.key())
            {
                *selected = false;
            }
        }

        if self.display_rows.is_empty() {
            self.state.select(None);
        } else {
            self.state.select(Some(0));
        }

        let mut message = format!(
            "Reclaimed {} across {} files.",
            human_bytes(del.bytes_reclaimed as f64),
            del.files_deleted
        );
        if !del.failures.is_empty() {
            message.push_str(&format!(
                " {} item(s) failed to delete and were kept.",
                del.failures.len()
            ));
        }

        self.session_failures.extend(del.failures);
        self.status_message = Some((message, Instant::now()));
        self.deleting = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::action_for;
    use crate::models::{Category, Target};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use std::sync::mpsc;

    fn result(name: &str, size: u64, risk: RiskLevel, age_days: i64) -> DiscoveryResult {
        DiscoveryResult {
            target: Target::path(format!("/tmp/{name}")),
            size,
            size_basis: crate::models::SizeBasis::Logical,
            last_modified: Some(Utc::now() - chrono::Duration::days(age_days)),
            category: Category::BuildArtifact,
            risk_level: risk,
            risk_justification: String::new(),
            cleaner_id: "node".to_string(),
            repo_root_index: None,
            project_root_index: None,
            is_global: false,
        }
    }

    fn app(results: Vec<DiscoveryResult>) -> App {
        App::new(results, Path::new("/tmp"), Vec::new())
    }

    #[test]
    fn groups_by_risk_then_size_then_staleness() {
        let rows = group_results(vec![
            result("high", 1, RiskLevel::High, 0),
            result("big", 300_000_000, RiskLevel::Low, 0),
            result("stale", 2, RiskLevel::Low, 45),
            result("fresh", 3, RiskLevel::Low, 1),
        ]);

        let headers: Vec<_> = rows
            .iter()
            .filter_map(|row| match row {
                DisplayRow::Header(title) => Some(title.as_str()),
                _ => None,
            })
            .collect();

        assert_eq!(headers.len(), 4);
        assert!(headers[0].contains("HIGH RISK"));
        assert!(headers[1].contains("BIG WINS"));
        assert!(headers[2].contains("OLD & STALE"));
        assert!(headers[3].contains("GENERAL"));
    }

    #[test]
    fn high_risk_items_are_never_selected_by_default() {
        let app = app(vec![result("high", 1, RiskLevel::High, 0)]);
        assert_eq!(app.get_total_selected_size(), 0);
        assert_eq!(app.selected_results().len(), 0);
    }

    #[test]
    fn toggling_a_non_risk_header_selects_the_whole_section() {
        let mut app = app(vec![
            result("a", 10, RiskLevel::Low, 0),
            result("b", 20, RiskLevel::Low, 0),
        ]);
        app.state.select(Some(0)); // header
        app.toggle();

        assert_eq!(app.selected_results().len(), 2);
        assert_eq!(app.get_total_selected_size(), 30);

        // Toggling again deselects the section.
        app.toggle();
        assert_eq!(app.selected_results().len(), 0);
    }

    #[test]
    fn toggling_the_high_risk_header_does_nothing() {
        let mut app = app(vec![result("high", 10, RiskLevel::High, 0)]);
        app.state.select(Some(0));
        app.toggle();
        assert_eq!(app.selected_results().len(), 0);
    }

    #[test]
    fn navigation_is_safe_on_an_empty_list() {
        let mut app = app(Vec::new());
        app.state.select(Some(0));
        app.next();
        app.previous();
        app.page_down();
        app.page_up();
        app.toggle();
        assert!(app.display_rows.is_empty());
    }

    #[test]
    fn busy_state_blocks_navigation() {
        let mut app = app(vec![result("a", 1, RiskLevel::Low, 0)]);
        app.confirming_delete = true;
        app.next();
        assert_eq!(app.state.selected(), Some(0));
    }

    fn deleting_with(
        outcomes: Vec<(String, Result<(), String>)>,
        bytes: u64,
        files: usize,
    ) -> DeletionState {
        let (tx, rx) = mpsc::channel();
        drop(tx);
        let mut del = DeletionState::new(rx, outcomes.len());
        del.add_progress(files, bytes);
        for (key, outcome) in outcomes {
            del.record(key, outcome);
        }
        del
    }

    /// C5: a failed item must stay visible, and must not be counted as reclaimed.
    #[test]
    fn failed_items_stay_in_the_list() {
        let mut app = app(vec![
            result("ok", 10, RiskLevel::Low, 0),
            result("bad", 20, RiskLevel::Low, 0),
        ]);

        let del = deleting_with(
            vec![
                ("/tmp/ok".to_string(), Ok(())),
                ("/tmp/bad".to_string(), Err("permission denied".to_string())),
            ],
            10,
            1,
        );
        app.finish_deletion(del);

        let remaining: Vec<_> = app
            .display_rows
            .iter()
            .filter_map(|row| match row {
                DisplayRow::Item(r, selected) => Some((r.target.key(), *selected)),
                _ => None,
            })
            .collect();

        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].0, "/tmp/bad");
        assert!(!remaining[0].1, "failures are deselected");
        assert_eq!(app.session_failures.len(), 1);
        assert!(app.status_message.as_ref().unwrap().0.contains("failed"));
    }

    #[test]
    fn successful_items_are_removed_and_emptied_headers_dropped() {
        let mut app = app(vec![result("ok", 10, RiskLevel::Low, 0)]);
        let del = deleting_with(vec![("/tmp/ok".to_string(), Ok(()))], 10, 1);
        app.finish_deletion(del);

        assert!(app.display_rows.is_empty());
        assert_eq!(app.state.selected(), None);
        assert_eq!(app.session_reclaimed_bytes, 10);
        assert_eq!(app.session_files_deleted, 1);
        assert!(app.deleting.is_none());
    }

    #[test]
    fn drain_reports_completion_and_survives_a_closed_channel() {
        let (tx, rx) = mpsc::channel::<DeletionMsg>();
        let mut del = DeletionState::new(rx, 1);
        tx.send(DeletionMsg::Progress {
            files: 2,
            bytes: 10,
        })
        .unwrap();
        tx.send(DeletionMsg::ItemFinished {
            key: "/tmp/a".to_string(),
            result: Ok(()),
        })
        .unwrap();
        drop(tx);

        assert!(del.drain());
        assert_eq!(del.files_deleted, 2);
        assert_eq!(del.bytes_reclaimed, 10);
        assert_eq!(del.succeeded.len(), 1);

        // A channel that never delivers an item still terminates on disconnect.
        let (tx, rx) = mpsc::channel::<DeletionMsg>();
        let mut abandoned = DeletionState::new(rx, 5);
        drop(tx);
        assert!(abandoned.drain(), "a lost worker must not hang the UI");
    }

    // -- navigation: the regression that shipped ----------------------------

    #[test]
    fn down_moves_the_cursor() {
        let mut app = app(vec![
            result("a", 1, RiskLevel::Low, 0),
            result("b", 2, RiskLevel::Low, 0),
        ]);
        app.state.select(Some(0));

        app.next();
        assert_eq!(app.state.selected(), Some(1));
    }

    #[test]
    fn down_stops_at_the_last_row() {
        let mut app = app(vec![result("a", 1, RiskLevel::Low, 0)]);
        let last = app.display_rows.len() - 1;
        app.state.select(Some(last));

        app.next();
        assert_eq!(app.state.selected(), Some(last));
    }

    #[test]
    fn up_stops_at_the_first_row() {
        let mut app = app(vec![
            result("a", 1, RiskLevel::Low, 0),
            result("b", 2, RiskLevel::Low, 0),
        ]);
        app.state.select(Some(1));

        app.previous();
        assert_eq!(app.state.selected(), Some(0));
        app.previous();
        assert_eq!(app.state.selected(), Some(0));
    }

    #[test]
    fn paging_moves_by_ten_and_clamps() {
        let rows = (0..25)
            .map(|i| result(&format!("r{i}"), 1, RiskLevel::Low, 0))
            .collect::<Vec<_>>();
        let mut app = app(rows);

        let last = app.display_rows.len() - 1;

        app.state.select(Some(0));
        app.page_down();
        assert_eq!(app.state.selected(), Some(10));
        app.page_down();
        assert_eq!(app.state.selected(), Some(20));
        app.page_down();
        assert_eq!(app.state.selected(), Some(last), "clamped to the last row");

        app.page_up();
        assert_eq!(app.state.selected(), Some(last.saturating_sub(10)));
    }

    /// Every row must be reachable with Down alone; this is what was broken.
    #[test]
    fn pressing_down_reaches_every_row() {
        let mut app = app(vec![
            result("a", 1, RiskLevel::Low, 0),
            result("b", 2, RiskLevel::Low, 0),
            result("c", 3, RiskLevel::High, 0),
        ]);
        app.state.select(Some(0));

        let mut visited = vec![0];
        for _ in 0..app.display_rows.len() {
            app.next();
            visited.push(app.state.selected().unwrap());
        }

        let expected: Vec<usize> = (0..app.display_rows.len()).collect();
        assert_eq!(&visited[..app.display_rows.len()], &expected[..]);
    }

    #[test]
    fn navigation_leaves_selection_unset_on_an_empty_list() {
        let mut app = app(Vec::new());
        app.next();
        assert_eq!(
            app.state.selected(),
            None,
            "must not select a row that does not exist"
        );
        app.page_down();
        assert_eq!(app.state.selected(), None);
    }

    // -- the real key path ---------------------------------------------------

    fn press(app: &mut App, code: KeyCode) -> Effect {
        app.apply(action_for(
            KeyEvent::new(code, KeyModifiers::NONE),
            app.mode(),
        ))
    }

    /// A scripted session through the actual key mapping: move to the second
    /// item and select it.
    #[test]
    fn scripted_session_moves_and_selects_one_item() {
        let mut app = app(vec![
            result("a", 10, RiskLevel::Low, 0),
            result("b", 20, RiskLevel::Low, 0),
        ]);
        assert!(matches!(&app.display_rows[0], DisplayRow::Header(_)));

        press(&mut app, KeyCode::Down); // header -> first item
        press(&mut app, KeyCode::Down); // first item -> second item
        press(&mut app, KeyCode::Char(' '));

        // Expect the item actually under the cursor: grouping reorders rows.
        let expected = match &app.display_rows[app.state.selected().unwrap()] {
            DisplayRow::Item(r, selected) => {
                assert!(selected, "the row under the cursor should be selected");
                r.clone()
            }
            DisplayRow::Header(_) => panic!("cursor should be on an item"),
        };

        let selected = app.selected_results();
        assert_eq!(selected.len(), 1, "exactly one item selected");
        assert_eq!(selected[0].target.key(), expected.target.key());
        assert_eq!(app.get_total_selected_size(), expected.size);
    }

    #[test]
    fn enter_without_a_selection_does_not_open_the_dialog() {
        let mut app = app(vec![result("a", 10, RiskLevel::Low, 0)]);
        press(&mut app, KeyCode::Enter);
        assert!(!app.confirming_delete);
        assert_eq!(app.mode(), Mode::Normal);
    }

    #[test]
    fn enter_confirms_then_y_starts_the_deletion() {
        let mut app = app(vec![result("a", 10, RiskLevel::Low, 0)]);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Enter);

        assert!(app.confirming_delete);
        assert_eq!(app.mode(), Mode::Confirming);

        match press(&mut app, KeyCode::Char('y')) {
            Effect::StartDeletion(items) => assert_eq!(items.len(), 1),
            other => panic!("expected StartDeletion, got {other:?}"),
        }
        assert!(!app.confirming_delete);
    }

    #[test]
    fn escape_cancels_the_dialog_instead_of_quitting() {
        let mut app = app(vec![result("a", 10, RiskLevel::Low, 0)]);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Enter);
        assert!(app.confirming_delete);

        // Esc in the dialog must cancel, not exit the program.
        assert!(matches!(press(&mut app, KeyCode::Esc), Effect::None));
        assert!(!app.confirming_delete);

        // In normal mode Esc quits.
        assert!(matches!(press(&mut app, KeyCode::Esc), Effect::Quit));
    }

    #[test]
    fn navigation_is_blocked_while_the_dialog_is_open() {
        let mut app = app(vec![
            result("a", 10, RiskLevel::Low, 0),
            result("b", 10, RiskLevel::Low, 0),
        ]);
        press(&mut app, KeyCode::Down);
        let before = app.state.selected();

        app.confirming_delete = true;
        press(&mut app, KeyCode::Down);
        assert_eq!(app.state.selected(), before);
    }

    #[test]
    fn q_quits_from_normal_mode() {
        let mut app = app(vec![result("a", 1, RiskLevel::Low, 0)]);
        assert!(matches!(press(&mut app, KeyCode::Char('q')), Effect::Quit));
    }

    #[test]
    fn deletion_state_completes_when_all_items_report() {
        let (_tx, rx) = mpsc::channel::<DeletionMsg>();
        let mut del = DeletionState::new(rx, 2);
        assert!(!del.record("a".to_string(), Ok(())));
        assert!(del.record("b".to_string(), Err("nope".to_string())));
        assert_eq!(del.failures.len(), 1);
    }
}
