use color_eyre::eyre::Result;
use crossterm::event::KeyCode;

use crate::disable::DisableKind;
use crate::tui::actions::execute_delete;
use crate::tui::app::App;

pub fn handle_modal_delete_confirm(
    app: &mut App,
    code: KeyCode,
    kind: DisableKind,
    name: &str,
    is_disabled: bool,
    should_dismiss: &mut bool,
) -> Result<bool> {
    match code {
        KeyCode::Esc => {
            *should_dismiss = true;
        }
        KeyCode::Enter => {
            execute_delete(app, kind, name.to_owned(), is_disabled)?;
            return Ok(true);
        }
        _ => {}
    }
    Ok(false)
}
