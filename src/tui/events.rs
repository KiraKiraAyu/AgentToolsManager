use std::io;
use std::time::Duration;

use color_eyre::eyre::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use super::app::{ActiveModal, App, LINKS_TAB, OVERVIEW_TAB, RULES_TAB, clamp_indexes};
use super::render::{TABS, render};
use crate::status::inspect_surface;

mod main_handlers;
mod modal_handlers;

use main_handlers::{
    handle_delete_action, handle_navigation_down, handle_navigation_left, handle_navigation_right,
    handle_navigation_up, handle_repair_link_action, handle_rule_source_action,
    handle_space_action,
};
use modal_handlers::{handle_modal_delete_confirm, handle_modal_rule_source_confirm};

pub fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> Result<()> {
    loop {
        terminal.draw(|frame| render(frame, app))?;

        if event::poll(Duration::from_millis(100))? {
            let ev = event::read()?;
            if let Event::Key(key) = ev {
                if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
                    continue;
                }
                if app.active_modal != ActiveModal::None {
                    handle_modal_key(app, key.code)?;
                } else if handle_main_key(app, key.code)? {
                    break;
                }
            }
        }
    }
    Ok(())
}

fn handle_main_key(app: &mut App, key: KeyCode) -> Result<bool> {
    match key {
        // Quit
        KeyCode::Char('q') | KeyCode::Esc => return Ok(true),

        // Tab switching
        KeyCode::Char('[') => {
            app.tab = if app.tab == OVERVIEW_TAB {
                TABS.len() - 1
            } else {
                app.tab - 1
            };
        }
        KeyCode::Char(']') | KeyCode::Tab => {
            app.tab = (app.tab + 1) % TABS.len();
        }
        KeyCode::Char('1') => app.tab = OVERVIEW_TAB,
        KeyCode::Char('2') => app.tab = LINKS_TAB,
        KeyCode::Char('3') => app.tab = RULES_TAB,

        // Navigation
        KeyCode::Left => handle_navigation_left(app),
        KeyCode::Right => handle_navigation_right(app),
        KeyCode::Up => handle_navigation_up(app),
        KeyCode::Down => handle_navigation_down(app),

        // Actions
        KeyCode::Char('r') | KeyCode::Char('R') => {
            handle_repair_link_action(app)?;
        }
        KeyCode::Char('d') | KeyCode::Char('D') => {
            handle_delete_action(app);
        }
        KeyCode::Char('i') | KeyCode::Char('I') => {
            app.show_descriptions = !app.show_descriptions;
        }
        KeyCode::Char('f') | KeyCode::Char('F') => {
            app.status = inspect_surface(&app.surface)?;
            clamp_indexes(app);
        }
        KeyCode::Char(' ') if app.tab == OVERVIEW_TAB => {
            handle_space_action(app)?;
        }
        KeyCode::Char(' ') | KeyCode::Enter if app.tab == RULES_TAB => {
            handle_rule_source_action(app);
        }
        _ => {}
    }
    Ok(false)
}

fn handle_modal_key(app: &mut App, code: KeyCode) -> Result<()> {
    let mut modal = app.active_modal.clone();
    let mut should_dismiss = false;
    let mut should_refresh = false;

    let early_return = match &mut modal {
        ActiveModal::None => false,
        ActiveModal::DeleteConfirm {
            kind,
            name,
            is_disabled,
        } => {
            handle_modal_delete_confirm(app, code, *kind, name, *is_disabled, &mut should_dismiss)?
        }
        ActiveModal::RuleSourceConfirm { tool } => {
            handle_modal_rule_source_confirm(app, code, *tool, &mut should_dismiss)?
        }
        ActiveModal::Message { .. } => {
            if matches!(code, KeyCode::Esc | KeyCode::Enter) {
                should_dismiss = true;
                should_refresh = true;
            }
            false
        }
    };

    if early_return {
        return Ok(());
    }

    if should_dismiss {
        app.active_modal = ActiveModal::None;
    } else {
        app.active_modal = modal;
    }

    if should_refresh {
        app.status = inspect_surface(&app.surface)?;
        clamp_indexes(app);
    }

    Ok(())
}
