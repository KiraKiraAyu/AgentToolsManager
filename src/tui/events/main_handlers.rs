use color_eyre::eyre::Result;

use crate::links::{LinkState, ToolTarget};
use crate::status::inspect_surface;
use crate::tui::actions::{execute_disable, execute_enable};
use crate::tui::app::{
    ActiveModal, App, LINKS_TAB, OVERVIEW_TAB, Pane, RULES_TAB, clamp_indexes, kind_from_dir_name,
};

pub fn handle_navigation_left(app: &mut App) {
    if app.tab == OVERVIEW_TAB {
        app.overview_pane_focused = match app.overview_pane_focused {
            Pane::FarRight => Pane::Right,
            Pane::Right => Pane::Middle,
            Pane::Middle => Pane::Left,
            Pane::Left => Pane::Left,
        };
    } else if app.tab == LINKS_TAB {
        app.links_pane_focused = Pane::Left;
    }
}

pub fn handle_navigation_right(app: &mut App) {
    if app.tab == OVERVIEW_TAB {
        let is_mcp = app
            .status
            .directories
            .get(app.overview_dir_index)
            .map(|d| d.name == "mcp")
            .unwrap_or(false);
        app.overview_pane_focused = match app.overview_pane_focused {
            Pane::Left => Pane::Middle,
            Pane::Middle => Pane::Right,
            Pane::Right => {
                if is_mcp {
                    Pane::FarRight
                } else {
                    Pane::Right
                }
            }
            Pane::FarRight => Pane::FarRight,
        };
    } else if app.tab == LINKS_TAB {
        app.links_pane_focused = Pane::Right;
    }
}

pub fn handle_navigation_up(app: &mut App) {
    if app.tab == OVERVIEW_TAB {
        match app.overview_pane_focused {
            Pane::Left => {
                let len = app.status.directories.len();
                if len > 0 {
                    if app.overview_dir_index == 0 {
                        app.overview_dir_index = len - 1;
                    } else {
                        app.overview_dir_index -= 1;
                    }
                    app.overview_entry_index = 0;
                    app.disabled_entry_index = 0;
                    app.unsynced_entry_index = 0;
                }
            }
            Pane::Middle => {
                let len = app.status.directories[app.overview_dir_index]
                    .entry_names
                    .len();
                if len > 0 {
                    if app.overview_entry_index == 0 {
                        app.overview_entry_index = len - 1;
                    } else {
                        app.overview_entry_index -= 1;
                    }
                }
            }
            Pane::Right => {
                let len = app.status.disable[app.overview_dir_index].entry_names.len();
                if len > 0 {
                    if app.disabled_entry_index == 0 {
                        app.disabled_entry_index = len - 1;
                    } else {
                        app.disabled_entry_index -= 1;
                    }
                }
            }
            Pane::FarRight => {
                let len = app.status.mcp.unsynced_servers.len();
                if len > 0 {
                    if app.unsynced_entry_index == 0 {
                        app.unsynced_entry_index = len - 1;
                    } else {
                        app.unsynced_entry_index -= 1;
                    }
                }
            }
        }
    } else if app.tab == LINKS_TAB {
        match app.links_pane_focused {
            Pane::Left => {
                if app.links_dir_index == 0 {
                    app.links_dir_index = 2;
                } else {
                    app.links_dir_index -= 1;
                }
                app.links_entry_index = 0;
            }
            Pane::Right => {
                let selected_tool = match app.links_dir_index {
                    0 => ToolTarget::Claude,
                    1 => ToolTarget::Codex,
                    _ => ToolTarget::Gemini,
                };
                let link_count = app
                    .status
                    .links
                    .iter()
                    .filter(|l| l.tool == selected_tool)
                    .count();
                if link_count > 0 {
                    if app.links_entry_index == 0 {
                        app.links_entry_index = link_count - 1;
                    } else {
                        app.links_entry_index -= 1;
                    }
                }
            }
            _ => {}
        }
    } else if app.tab == RULES_TAB {
        let len = app.status.global_rules.sources.len();
        if len > 0 {
            if app.rules_source_index == 0 {
                app.rules_source_index = len - 1;
            } else {
                app.rules_source_index -= 1;
            }
        }
    }
}

pub fn handle_navigation_down(app: &mut App) {
    if app.tab == OVERVIEW_TAB {
        match app.overview_pane_focused {
            Pane::Left => {
                let len = app.status.directories.len();
                if len > 0 {
                    if app.overview_dir_index + 1 < len {
                        app.overview_dir_index += 1;
                    } else {
                        app.overview_dir_index = 0;
                    }
                    app.overview_entry_index = 0;
                    app.disabled_entry_index = 0;
                    app.unsynced_entry_index = 0;
                }
            }
            Pane::Middle => {
                let len = app.status.directories[app.overview_dir_index]
                    .entry_names
                    .len();
                if len > 0 {
                    if app.overview_entry_index + 1 < len {
                        app.overview_entry_index += 1;
                    } else {
                        app.overview_entry_index = 0;
                    }
                }
            }
            Pane::Right => {
                let len = app.status.disable[app.overview_dir_index].entry_names.len();
                if len > 0 {
                    if app.disabled_entry_index + 1 < len {
                        app.disabled_entry_index += 1;
                    } else {
                        app.disabled_entry_index = 0;
                    }
                }
            }
            Pane::FarRight => {
                let len = app.status.mcp.unsynced_servers.len();
                if len > 0 {
                    if app.unsynced_entry_index + 1 < len {
                        app.unsynced_entry_index += 1;
                    } else {
                        app.unsynced_entry_index = 0;
                    }
                }
            }
        }
    } else if app.tab == LINKS_TAB {
        match app.links_pane_focused {
            Pane::Left => {
                if app.links_dir_index + 1 < 3 {
                    app.links_dir_index += 1;
                } else {
                    app.links_dir_index = 0;
                }
                app.links_entry_index = 0;
            }
            Pane::Right => {
                let selected_tool = match app.links_dir_index {
                    0 => ToolTarget::Claude,
                    1 => ToolTarget::Codex,
                    _ => ToolTarget::Gemini,
                };
                let link_count = app
                    .status
                    .links
                    .iter()
                    .filter(|l| l.tool == selected_tool)
                    .count();
                if link_count > 0 {
                    if app.links_entry_index + 1 < link_count {
                        app.links_entry_index += 1;
                    } else {
                        app.links_entry_index = 0;
                    }
                }
            }
            _ => {}
        }
    } else if app.tab == RULES_TAB {
        let len = app.status.global_rules.sources.len();
        if len > 0 {
            if app.rules_source_index + 1 < len {
                app.rules_source_index += 1;
            } else {
                app.rules_source_index = 0;
            }
        }
    }
}

pub fn handle_repair_link_action(app: &mut App) -> Result<()> {
    if app.tab == LINKS_TAB && app.links_pane_focused == Pane::Right {
        let selected_tool = match app.links_dir_index {
            0 => ToolTarget::Claude,
            1 => ToolTarget::Codex,
            _ => ToolTarget::Gemini,
        };
        let links_filtered = app
            .status
            .links
            .iter()
            .filter(|l| l.tool == selected_tool)
            .collect::<Vec<_>>();
        if !links_filtered.is_empty() && app.links_entry_index < links_filtered.len() {
            let link = links_filtered[app.links_entry_index];
            if link.state == LinkState::WrongTarget || link.state == LinkState::NotSymlink {
                let spec = crate::links::specs_for(
                    &app.surface,
                    &crate::paths::home_dir()?,
                    &[selected_tool],
                )
                .into_iter()
                .find(|s| s.link_path == link.link_path);
                if let Some(spec) = spec {
                    match crate::links::repair_link(&spec) {
                        Ok(()) => {
                            app.active_modal = ActiveModal::Message {
                                title: "Repair Success".to_owned(),
                                message: format!(
                                    "Successfully repaired link: {}\nExisting content was preserved in the managed surface or its backup directory.",
                                    link.link_path.display()
                                ),
                                is_error: false,
                            };
                        }
                        Err(e) => {
                            app.active_modal = ActiveModal::Message {
                                title: "Repair Error".to_owned(),
                                message: e.to_string(),
                                is_error: true,
                            };
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn handle_delete_action(app: &mut App) {
    if app.tab == OVERVIEW_TAB {
        match app.overview_pane_focused {
            Pane::Middle => {
                let dir = &app.status.directories[app.overview_dir_index];
                if !dir.entry_names.is_empty() {
                    let entry_name = &dir.entry_names[app.overview_entry_index];
                    let kind = kind_from_dir_name(&dir.name);
                    app.active_modal = ActiveModal::DeleteConfirm {
                        kind,
                        name: entry_name.clone(),
                        is_disabled: false,
                    };
                }
            }
            Pane::Right => {
                let dir = &app.status.disable[app.overview_dir_index];
                if !dir.entry_names.is_empty() {
                    let entry_name = &dir.entry_names[app.disabled_entry_index];
                    let kind = kind_from_dir_name(&dir.name);
                    app.active_modal = ActiveModal::DeleteConfirm {
                        kind,
                        name: entry_name.clone(),
                        is_disabled: true,
                    };
                }
            }
            _ => {}
        }
    }
}

pub fn handle_space_action(app: &mut App) -> Result<()> {
    let dir = &app.status.directories[app.overview_dir_index];
    let is_mcp = dir.name == "mcp";
    match app.overview_pane_focused {
        Pane::Middle => {
            if !dir.entry_names.is_empty() {
                let entry_name = &dir.entry_names[app.overview_entry_index];
                let kind = kind_from_dir_name(&dir.name);
                execute_disable(app, kind, entry_name.clone())?;
            }
        }
        Pane::Right => {
            let disable_dir = &app.status.disable[app.overview_dir_index];
            if !disable_dir.entry_names.is_empty() {
                let entry_name = &disable_dir.entry_names[app.disabled_entry_index];
                let kind = kind_from_dir_name(&dir.name);
                execute_enable(app, kind, entry_name.clone())?;
            }
        }
        Pane::FarRight if is_mcp && !app.status.mcp.unsynced_servers.is_empty() => {
            let unsynced = &app.status.mcp.unsynced_servers[app.unsynced_entry_index];
            let name = &unsynced.0;
            let config = unsynced.2.clone();
            crate::mcp::import_unsynced_server(&app.surface, name, config)?;
            app.status = inspect_surface(&app.surface)?;
            clamp_indexes(app);
        }
        _ => {}
    }
    Ok(())
}

pub fn handle_rule_source_action(app: &mut App) {
    if app.tab != RULES_TAB {
        return;
    }
    let Some(source) = app.status.global_rules.sources.get(app.rules_source_index) else {
        return;
    };

    if source.is_selectable() {
        app.active_modal = ActiveModal::RuleSourceConfirm { tool: source.tool };
    } else {
        app.active_modal = ActiveModal::Message {
            title: "Rules Source Unavailable".to_owned(),
            message: format!(
                "{} cannot be selected because its global rules file is missing or unreadable: {}",
                source.tool.name(),
                source.path.display()
            ),
            is_error: true,
        };
    }
}
