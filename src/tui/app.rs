use std::path::PathBuf;

use crate::disable::DisableKind;
use crate::links::ToolTarget;
use crate::status::SurfaceStatus;

use ratatui::widgets::ListState;

pub const OVERVIEW_TAB: usize = 0;
pub const LINKS_TAB: usize = 1;
pub const RULES_TAB: usize = 2;

pub struct App {
    pub surface: PathBuf,
    pub status: SurfaceStatus,
    pub tab: usize,
    pub active_modal: ActiveModal,

    // Directory navigation state
    pub overview_dir_index: usize,
    pub overview_entry_index: usize,
    pub disabled_entry_index: usize,
    pub unsynced_entry_index: usize,
    pub overview_pane_focused: Pane,

    // Links navigation state
    pub links_dir_index: usize,
    pub links_entry_index: usize,
    pub links_pane_focused: Pane,

    // Global rules source navigation state
    pub rules_source_index: usize,

    // Whether to show entry descriptions (skills/agents/mcp) in the overview
    pub show_descriptions: bool,

    // Persistent ListStates for scrolling
    pub overview_dir_list_state: ListState,
    pub overview_enabled_list_state: ListState,
    pub overview_disabled_list_state: ListState,
    pub overview_unsynced_list_state: ListState,
    pub links_tool_list_state: ListState,
    pub links_detail_list_state: ListState,
    pub rules_source_list_state: ListState,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Left,
    Middle,
    Right,
    FarRight,
}

#[derive(Clone, PartialEq, Eq)]
pub enum ActiveModal {
    None,
    DeleteConfirm {
        kind: DisableKind,
        name: String,
        is_disabled: bool,
    },
    RuleSourceConfirm {
        tool: ToolTarget,
    },
    Message {
        title: String,
        message: String,
        is_error: bool,
    },
}

pub fn clamp_indexes(app: &mut App) {
    if app.overview_dir_index >= app.status.directories.len() {
        app.overview_dir_index = app.status.directories.len().saturating_sub(1);
    }
    let current_overview_dir = &app.status.directories[app.overview_dir_index];
    if app.overview_entry_index >= current_overview_dir.entry_names.len() {
        app.overview_entry_index = current_overview_dir.entry_names.len().saturating_sub(1);
    }

    let current_disable_dir = &app.status.disable[app.overview_dir_index];
    if app.disabled_entry_index >= current_disable_dir.entry_names.len() {
        app.disabled_entry_index = current_disable_dir.entry_names.len().saturating_sub(1);
    }

    let is_mcp = current_overview_dir.name == "mcp";
    if is_mcp {
        let unsynced_len = app.status.mcp.unsynced_servers.len();
        if app.unsynced_entry_index >= unsynced_len {
            app.unsynced_entry_index = unsynced_len.saturating_sub(1);
        }
    }

    if app.links_dir_index >= 3 {
        app.links_dir_index = 2;
    }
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
    if app.links_entry_index >= link_count {
        app.links_entry_index = link_count.saturating_sub(1);
    }

    let rules_count = app.status.global_rules.sources.len();
    if app.rules_source_index >= rules_count {
        app.rules_source_index = rules_count.saturating_sub(1);
    }
}

pub fn kind_from_dir_name(name: &str) -> DisableKind {
    match name {
        "agents" => DisableKind::Agents,
        "skills" => DisableKind::Skills,
        "hooks" => DisableKind::Hooks,
        "rules" => DisableKind::Rules,
        "mcp" => DisableKind::Mcp,
        _ => DisableKind::Skills,
    }
}
