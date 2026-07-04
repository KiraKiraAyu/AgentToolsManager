use std::io;
use std::path::PathBuf;

use color_eyre::eyre::Result;
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

pub mod actions;
pub mod app;
mod events;
mod modal;
mod render;

use crate::status::inspect_surface;
use app::{ActiveModal, App, Pane};
use events::run_loop;

pub fn run(surface: PathBuf) -> Result<()> {
    let home = crate::paths::home_dir()?;
    let _ = crate::links::ensure_silent_missing_links(&surface, &home);
    let status = inspect_surface(&surface)?;
    let mut app = App {
        surface,
        status,
        tab: 0,
        active_modal: ActiveModal::None,
        overview_dir_index: 0,
        overview_entry_index: 0,
        disabled_entry_index: 0,
        unsynced_entry_index: 0,
        overview_pane_focused: Pane::Left,
        links_dir_index: 0,
        links_entry_index: 0,
        links_pane_focused: Pane::Left,
        overview_dir_list_state: ratatui::widgets::ListState::default(),
        overview_enabled_list_state: ratatui::widgets::ListState::default(),
        overview_disabled_list_state: ratatui::widgets::ListState::default(),
        overview_unsynced_list_state: ratatui::widgets::ListState::default(),
        links_tool_list_state: ratatui::widgets::ListState::default(),
        links_detail_list_state: ratatui::widgets::ListState::default(),
    };

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = run_loop(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    result
}
