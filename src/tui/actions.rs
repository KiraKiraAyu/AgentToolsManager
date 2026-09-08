use std::path::Path;

use color_eyre::eyre::Result;

use super::app::{ActiveModal, App, clamp_indexes};
use crate::disable::{DisableKind, disable_entry, enable_entry};
use crate::links::ToolTarget;

use crate::status::inspect_surface;

pub fn execute_disable(app: &mut App, kind: DisableKind, name: String) -> Result<()> {
    if kind == DisableKind::Mcp {
        crate::mcp::disable_mcp_server(&app.surface, &name)?;
        app.status = inspect_surface(&app.surface)?;
        clamp_indexes(app);
        return Ok(());
    }

    match disable_entry(&app.surface, kind, Path::new(&name)) {
        Ok(_) => {
            app.active_modal = ActiveModal::None;
            app.status = inspect_surface(&app.surface)?;
            clamp_indexes(app);
        }
        Err(e) => {
            app.active_modal = ActiveModal::Message {
                title: "Disable Error".to_owned(),
                message: e.to_string(),
                is_error: true,
            };
        }
    }
    Ok(())
}

pub fn execute_enable(app: &mut App, kind: DisableKind, name: String) -> Result<()> {
    if kind == DisableKind::Mcp {
        crate::mcp::enable_mcp_server(&app.surface, &name)?;
        app.status = inspect_surface(&app.surface)?;
        clamp_indexes(app);
        return Ok(());
    }

    match enable_entry(&app.surface, kind, Path::new(&name)) {
        Ok(_) => {
            app.active_modal = ActiveModal::None;
            app.status = inspect_surface(&app.surface)?;
            clamp_indexes(app);
        }
        Err(e) => {
            app.active_modal = ActiveModal::Message {
                title: "Enable Error".to_owned(),
                message: e.to_string(),
                is_error: true,
            };
        }
    }
    Ok(())
}

pub fn execute_delete(
    app: &mut App,
    kind: DisableKind,
    name: String,
    is_disabled: bool,
) -> Result<()> {
    if kind == DisableKind::Mcp {
        crate::mcp::delete_mcp_server(&app.surface, &name, is_disabled)?;
        app.active_modal = ActiveModal::None;
        app.status = inspect_surface(&app.surface)?;
        clamp_indexes(app);
        return Ok(());
    }

    let base_dir = if is_disabled {
        app.surface.join("disabled").join(kind.directory())
    } else {
        app.surface.join(kind.directory())
    };
    let entry_path = base_dir.join(&name);

    if entry_path.exists() {
        if entry_path.is_dir() {
            std::fs::remove_dir_all(&entry_path)?;
        } else {
            std::fs::remove_file(&entry_path)?;
        }
    }
    app.active_modal = ActiveModal::None;
    app.status = inspect_surface(&app.surface)?;
    clamp_indexes(app);
    Ok(())
}

pub fn execute_rule_source_selection(app: &mut App, tool: ToolTarget) -> Result<()> {
    let home = crate::paths::home_dir()?;
    match crate::rules::select_source(&app.surface, &home, tool) {
        Ok(_) => {
            app.status = inspect_surface(&app.surface)?;
            clamp_indexes(app);
            app.active_modal = ActiveModal::Message {
                title: "Global Rules Unified".to_owned(),
                message: format!(
                    "{} is now the shared global rules source for Claude, Codex, Gemini, and Pi.",
                    tool.name()
                ),
                is_error: false,
            };
        }
        Err(error) => {
            app.active_modal = ActiveModal::Message {
                title: "Rules Selection Error".to_owned(),
                message: error.to_string(),
                is_error: true,
            };
        }
    }
    Ok(())
}
