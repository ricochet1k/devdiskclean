//! Keyboard mapping.
//!
//! Kept as pure data → action so every binding is testable without a terminal.
//! The event loop in `main` only has to turn an `Action` into an effect.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

/// Which modal state the UI is in. The same key means different things.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Confirming,
    Deleting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    MoveNext,
    MovePrevious,
    PageNext,
    PagePrevious,
    Toggle,
    /// Enter: ask for confirmation if anything is selected.
    RequestDelete,
    /// `y` in the confirmation dialog.
    ConfirmDelete,
    /// `n`/Esc in the confirmation dialog.
    CancelDelete,
    Ignore,
}

pub fn action_for(key: KeyEvent, mode: Mode) -> Action {
    // Terminals that report key releases (kitty protocol) must not double-fire.
    if key.kind != KeyEventKind::Press {
        return Action::Ignore;
    }

    // Ctrl-C must always work, including while a deletion is running.
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        return Action::Quit;
    }

    match mode {
        Mode::Confirming => match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => Action::ConfirmDelete,
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => Action::CancelDelete,
            _ => Action::Ignore,
        },
        Mode::Deleting => Action::Ignore,
        Mode::Normal => match key.code {
            KeyCode::Char('q') | KeyCode::Esc => Action::Quit,
            KeyCode::Down | KeyCode::Char('j') => Action::MoveNext,
            KeyCode::Up | KeyCode::Char('k') => Action::MovePrevious,
            KeyCode::PageDown => Action::PageNext,
            KeyCode::PageUp => Action::PagePrevious,
            KeyCode::Char(' ') => Action::Toggle,
            KeyCode::Enter => Action::RequestDelete,
            _ => Action::Ignore,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn navigation_keys_move_the_cursor() {
        assert_eq!(
            action_for(key(KeyCode::Down), Mode::Normal),
            Action::MoveNext
        );
        assert_eq!(
            action_for(key(KeyCode::Up), Mode::Normal),
            Action::MovePrevious
        );
        assert_eq!(
            action_for(key(KeyCode::Char('j')), Mode::Normal),
            Action::MoveNext
        );
        assert_eq!(
            action_for(key(KeyCode::Char('k')), Mode::Normal),
            Action::MovePrevious
        );
        assert_eq!(
            action_for(key(KeyCode::PageDown), Mode::Normal),
            Action::PageNext
        );
        assert_eq!(
            action_for(key(KeyCode::PageUp), Mode::Normal),
            Action::PagePrevious
        );
    }

    #[test]
    fn space_toggles_and_enter_requests_deletion() {
        assert_eq!(
            action_for(key(KeyCode::Char(' ')), Mode::Normal),
            Action::Toggle
        );
        assert_eq!(
            action_for(key(KeyCode::Enter), Mode::Normal),
            Action::RequestDelete
        );
    }

    #[test]
    fn quit_keys() {
        assert_eq!(
            action_for(key(KeyCode::Char('q')), Mode::Normal),
            Action::Quit
        );
        assert_eq!(action_for(key(KeyCode::Esc), Mode::Normal), Action::Quit);
    }

    #[test]
    fn ctrl_c_quits_in_every_mode() {
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        for mode in [Mode::Normal, Mode::Confirming, Mode::Deleting] {
            assert_eq!(action_for(ctrl_c, mode), Action::Quit, "{mode:?}");
        }
    }

    #[test]
    fn key_releases_are_ignored() {
        let release =
            KeyEvent::new_with_kind(KeyCode::Down, KeyModifiers::NONE, KeyEventKind::Release);
        assert_eq!(action_for(release, Mode::Normal), Action::Ignore);
    }

    #[test]
    fn confirmation_dialog_only_accepts_yes_no() {
        assert_eq!(
            action_for(key(KeyCode::Char('y')), Mode::Confirming),
            Action::ConfirmDelete
        );
        assert_eq!(
            action_for(key(KeyCode::Char('N')), Mode::Confirming),
            Action::CancelDelete
        );
        assert_eq!(
            action_for(key(KeyCode::Esc), Mode::Confirming),
            Action::CancelDelete
        );
        // Enter must not re-trigger the dialog.
        assert_eq!(
            action_for(key(KeyCode::Enter), Mode::Confirming),
            Action::Ignore
        );
        assert_eq!(
            action_for(key(KeyCode::Down), Mode::Confirming),
            Action::Ignore
        );
    }

    #[test]
    fn deletion_blocks_navigation_and_quit() {
        for code in [
            KeyCode::Down,
            KeyCode::Up,
            KeyCode::Char(' '),
            KeyCode::Enter,
            KeyCode::Char('q'),
            KeyCode::Esc,
        ] {
            assert_eq!(
                action_for(key(code), Mode::Deleting),
                Action::Ignore,
                "{code:?}"
            );
        }
    }
}
