use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph, Tabs, Wrap};

use super::app::{ActiveModal, App, LINKS_TAB, OVERVIEW_TAB, Pane, RULES_TAB};
use super::modal::render_modal;
use crate::links::{LinkKind, LinkState, ToolTarget};

pub const TABS: &[&str] = &["Overview", "Links", "Rules"];

pub fn render(frame: &mut Frame<'_>, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(frame.area());

    let title = Paragraph::new(Line::from(vec![
        Span::styled(
            "AgentToolsManager",
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::raw(app.surface.display().to_string()),
    ]))
    .block(Block::default().borders(Borders::ALL));
    frame.render_widget(title, chunks[0]);

    let tabs = Tabs::new(TABS.iter().map(|tab| Line::from(*tab)).collect::<Vec<_>>())
        .select(app.tab)
        .highlight_style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .block(Block::default().borders(Borders::ALL));
    frame.render_widget(tabs, chunks[1]);

    match app.tab {
        OVERVIEW_TAB => render_overview(frame, chunks[2], app),
        LINKS_TAB => render_links(frame, chunks[2], app),
        RULES_TAB => render_rules(frame, chunks[2], app),
        _ => {}
    }

    let footer_text = if app.active_modal == ActiveModal::None {
        match app.tab {
            OVERVIEW_TAB => {
                let current_dir = app.status.directories.get(app.overview_dir_index);
                let is_mcp = current_dir.map(|d| d.name == "mcp").unwrap_or(false);
                if is_mcp {
                    " [1-3] SelectTab | Tab/[] SwitchTab | Left/Right SwitchCol | Up/Down Scroll | Space Toggle/Sync | d Delete | i Desc | f Refresh | q Quit "
                } else {
                    " [1-3] SelectTab | Tab/[] SwitchTab | Left/Right SwitchCol | Up/Down Scroll | Space Toggle | d Delete | i Desc | f Refresh | q Quit "
                }
            }
            LINKS_TAB => {
                " [1-3] SelectTab | Tab/[] SwitchTab | Left/Right SwitchCol | Up/Down Scroll | r Repair | f Refresh | q Quit "
            }
            RULES_TAB => {
                " [1-3] SelectTab | Tab/[] SwitchTab | Up/Down Select Source | Enter/Space Use Source | f Refresh | q Quit "
            }
            _ => " [1-3] SelectTab | Tab/[] SwitchTab | f Refresh | q Quit ",
        }
    } else {
        " Enter Submit/Confirm | Esc Cancel/Dismiss | Tab/Arrows Move Focus "
    };
    let footer = Paragraph::new(footer_text).style(
        Style::default()
            .bg(Color::Blue)
            .fg(Color::White)
            .add_modifier(Modifier::BOLD),
    );
    frame.render_widget(footer, chunks[3]);

    render_modal(frame, app);
}

/// Usable text width for wrapped descriptions inside a bordered list column:
/// subtract the two border cells and the two-cell highlight symbol shift.
fn description_wrap_width(area: Rect) -> usize {
    usize::from(area.width).saturating_sub(4).max(1)
}

fn entry_list_item(
    name: &str,
    description: Option<&str>,
    show_descriptions: bool,
    width: usize,
) -> ListItem<'static> {
    let mut lines = vec![Line::from(name.to_owned())];
    if show_descriptions && let Some(description) = description {
        for wrapped in textwrap::wrap(description, width.max(1)) {
            lines.push(Line::from(Span::styled(
                wrapped.into_owned(),
                Style::default().fg(Color::DarkGray),
            )));
        }
    }
    ListItem::new(lines)
}

fn render_overview(frame: &mut Frame<'_>, area: Rect, app: &mut App) {
    let current_dir = app.status.directories.get(app.overview_dir_index);
    let is_mcp = current_dir.map(|d| d.name == "mcp").unwrap_or(false);

    let chunks = if is_mcp {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(22),
                Constraint::Percentage(33),
                Constraint::Percentage(33),
                Constraint::Percentage(34),
            ])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(22),
                Constraint::Percentage(50),
                Constraint::Percentage(50),
            ])
            .split(area)
    };

    let left_focused = app.overview_pane_focused == Pane::Left;
    let left_border_style = if left_focused {
        Style::default()
            .fg(Color::Blue)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let dir_items = app
        .status
        .directories
        .iter()
        .map(|dir| ListItem::new(format!("{:<12} {:>4}", dir.name, dir.entries,)))
        .collect::<Vec<_>>();

    let left_block = Block::default()
        .title(" Categories ")
        .title_alignment(ratatui::layout::Alignment::Center)
        .borders(Borders::ALL)
        .border_style(left_border_style);

    app.overview_dir_list_state
        .select(Some(app.overview_dir_index));

    frame.render_stateful_widget(
        List::new(dir_items)
            .block(left_block)
            .highlight_style(
                Style::default()
                    .bg(Color::Blue)
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("> "),
        chunks[0],
        &mut app.overview_dir_list_state,
    );

    // Middle column: Enabled entries
    let middle_focused = app.overview_pane_focused == Pane::Middle;
    let middle_border_style = if middle_focused {
        Style::default()
            .fg(Color::Blue)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let selected_dir = &app.status.directories[app.overview_dir_index];
    let enabled_items = selected_dir
        .entry_names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            entry_list_item(
                name,
                selected_dir
                    .entry_descriptions
                    .get(index)
                    .and_then(Option::as_deref),
                app.show_descriptions,
                description_wrap_width(chunks[1]),
            )
        })
        .collect::<Vec<_>>();

    let middle_block = Block::default()
        .title(format!(" Enabled: {} ", selected_dir.name))
        .title_alignment(ratatui::layout::Alignment::Center)
        .borders(Borders::ALL)
        .border_style(middle_border_style);

    if selected_dir.entry_names.is_empty() {
        app.overview_enabled_list_state.select(None);
    } else {
        app.overview_enabled_list_state
            .select(Some(app.overview_entry_index));
    }

    let middle_highlight_style = if middle_focused {
        Style::default()
            .bg(Color::Blue)
            .fg(Color::White)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let middle_highlight_symbol = if middle_focused { "> " } else { "  " };

    let middle_list = List::new(enabled_items)
        .block(middle_block)
        .highlight_style(middle_highlight_style)
        .highlight_symbol(middle_highlight_symbol);

    frame.render_stateful_widget(middle_list, chunks[1], &mut app.overview_enabled_list_state);

    // Right column: Disabled entries
    let right_focused = app.overview_pane_focused == Pane::Right;
    let right_border_style = if right_focused {
        Style::default()
            .fg(Color::Blue)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let selected_disable_dir = &app.status.disable[app.overview_dir_index];
    let disabled_items = selected_disable_dir
        .entry_names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            entry_list_item(
                name,
                selected_disable_dir
                    .entry_descriptions
                    .get(index)
                    .and_then(Option::as_deref),
                app.show_descriptions,
                description_wrap_width(chunks[2]),
            )
        })
        .collect::<Vec<_>>();

    let right_block = Block::default()
        .title(format!(" Disabled: {} ", selected_disable_dir.name))
        .title_alignment(ratatui::layout::Alignment::Center)
        .borders(Borders::ALL)
        .border_style(right_border_style);

    if selected_disable_dir.entry_names.is_empty() {
        app.overview_disabled_list_state.select(None);
    } else {
        app.overview_disabled_list_state
            .select(Some(app.disabled_entry_index));
    }

    let right_highlight_style = if right_focused {
        Style::default()
            .bg(Color::Blue)
            .fg(Color::White)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let right_highlight_symbol = if right_focused { "> " } else { "  " };

    let right_list = List::new(disabled_items)
        .block(right_block)
        .highlight_style(right_highlight_style)
        .highlight_symbol(right_highlight_symbol);

    frame.render_stateful_widget(right_list, chunks[2], &mut app.overview_disabled_list_state);

    if is_mcp {
        // FarRight column: Unsynced entries
        let far_right_focused = app.overview_pane_focused == Pane::FarRight;
        let far_right_border_style = if far_right_focused {
            Style::default()
                .fg(Color::Blue)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::DarkGray)
        };

        let unsynced_items = app
            .status
            .mcp
            .unsynced_servers
            .iter()
            .map(|(name, sources, _)| {
                entry_list_item(
                    &format!("{} ({})", name, sources.join(", ")),
                    app.status
                        .mcp
                        .server_descriptions
                        .get(name)
                        .map(String::as_str),
                    app.show_descriptions,
                    description_wrap_width(chunks[3]),
                )
            })
            .collect::<Vec<_>>();

        let far_right_block = Block::default()
            .title(" Unsynced MCP ")
            .title_alignment(ratatui::layout::Alignment::Center)
            .borders(Borders::ALL)
            .border_style(far_right_border_style);

        if app.status.mcp.unsynced_servers.is_empty() {
            app.overview_unsynced_list_state.select(None);
        } else {
            app.overview_unsynced_list_state
                .select(Some(app.unsynced_entry_index));
        }

        let far_right_highlight_style = if far_right_focused {
            Style::default()
                .bg(Color::Blue)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };
        let far_right_highlight_symbol = if far_right_focused { "> " } else { "  " };

        let far_right_list = List::new(unsynced_items)
            .block(far_right_block)
            .highlight_style(far_right_highlight_style)
            .highlight_symbol(far_right_highlight_symbol);

        frame.render_stateful_widget(
            far_right_list,
            chunks[3],
            &mut app.overview_unsynced_list_state,
        );
    }
}

fn render_links(frame: &mut Frame<'_>, area: Rect, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .split(area);

    let left_focused = app.links_pane_focused == Pane::Left;
    let left_border_style = if left_focused {
        Style::default()
            .fg(Color::Blue)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let tools = ["Claude", "Codex", "Gemini"];
    let tool_items = tools
        .iter()
        .map(|name| ListItem::new(name.to_string()))
        .collect::<Vec<_>>();

    let left_block = Block::default()
        .title(" Selected Agent Tool ")
        .borders(Borders::ALL)
        .border_style(left_border_style);

    app.links_tool_list_state.select(Some(app.links_dir_index));

    frame.render_stateful_widget(
        List::new(tool_items)
            .block(left_block)
            .highlight_style(
                Style::default()
                    .bg(Color::Blue)
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("> "),
        chunks[0],
        &mut app.links_tool_list_state,
    );

    let right_focused = app.links_pane_focused == Pane::Right;
    let right_border_style = if right_focused {
        Style::default()
            .fg(Color::Blue)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let selected_tool = match app.links_dir_index {
        0 => ToolTarget::Claude,
        1 => ToolTarget::Codex,
        _ => ToolTarget::Gemini,
    };

    let links_filtered = app
        .status
        .links
        .iter()
        .filter(|link| link.tool == selected_tool)
        .collect::<Vec<_>>();

    let entry_items = links_filtered
        .iter()
        .map(|link| {
            let state_color = match link.state {
                LinkState::Correct => Color::Green,
                LinkState::Missing => Color::Red,
                LinkState::WrongTarget => Color::Yellow,
                LinkState::NotSymlink => Color::Yellow,
                LinkState::Broken => Color::LightRed,
            };
            let sub_dir = link
                .link_path
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
            ListItem::new(vec![
                Line::from(vec![
                    Span::styled(
                        format!("{:<15} ", sub_dir),
                        Style::default().add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("[{:?}]", link.state),
                        Style::default().fg(state_color),
                    ),
                    if link.state == LinkState::WrongTarget || link.state == LinkState::NotSymlink {
                        match link.kind {
                            LinkKind::Directory => Span::styled(
                                format!(" ({} existing entries)", link.existing_count.unwrap_or(0)),
                                Style::default().fg(Color::Yellow),
                            ),
                            LinkKind::File => Span::styled(
                                " (existing file will be backed up)",
                                Style::default().fg(Color::Yellow),
                            ),
                        }
                    } else {
                        Span::raw("")
                    },
                ]),
                Line::from(vec![Span::styled(
                    format!(
                        "  {} -> {}",
                        link.link_path.display(),
                        link.expected_target.display()
                    ),
                    Style::default().fg(Color::DarkGray),
                )]),
            ])
        })
        .collect::<Vec<_>>();

    let right_area = chunks[1];
    let selected_link =
        if !links_filtered.is_empty() && app.links_entry_index < links_filtered.len() {
            Some(links_filtered[app.links_entry_index])
        } else {
            None
        };

    let needs_repair_explanation = right_focused
        && selected_link
            .map(|link| link.state == LinkState::WrongTarget || link.state == LinkState::NotSymlink)
            .unwrap_or(false);

    let right_chunks = if needs_repair_explanation {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(4), Constraint::Length(8)])
            .split(right_area)
    } else {
        std::rc::Rc::new([right_area])
    };

    let right_block = Block::default()
        .title(format!(" Managed Links: {:?} ", selected_tool))
        .borders(Borders::ALL)
        .border_style(right_border_style);

    app.links_detail_list_state
        .select(Some(app.links_entry_index));

    let right_highlight_style = if right_focused {
        Style::default()
            .bg(Color::Blue)
            .fg(Color::White)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let right_highlight_symbol = if right_focused { "> " } else { "  " };

    frame.render_stateful_widget(
        List::new(entry_items)
            .block(right_block)
            .highlight_style(right_highlight_style)
            .highlight_symbol(right_highlight_symbol),
        right_chunks[0],
        &mut app.links_detail_list_state,
    );

    if needs_repair_explanation {
        let repair_steps = match selected_link.map(|link| link.kind) {
            Some(LinkKind::File) => vec![
                Line::from("1. Move the existing rules file into disabled/link-backups."),
                Line::from("2. Create a file symlink pointing to the shared AGENTS.md."),
            ],
            _ => vec![
                Line::from(format!(
                    "1. Move all existing entries ({} found) into the surface directory.",
                    selected_link
                        .and_then(|link| link.existing_count)
                        .unwrap_or(0)
                )),
                Line::from("2. Delete the old directory or incorrect symlink."),
                Line::from("3. Create a symlink pointing to the surface directory."),
            ],
        };
        let mut explanation_text = vec![
            Line::from(vec![
                Span::styled(
                    "⚠️  This link needs repair! Press ",
                    Style::default().fg(Color::Yellow),
                ),
                Span::styled(
                    "r",
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" to execute repair.", Style::default().fg(Color::Yellow)),
            ]),
            Line::from(""),
            Line::from("How it will be repaired:"),
        ];
        explanation_text.extend(repair_steps);

        let explanation_para = Paragraph::new(explanation_text)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(Color::Yellow))
                    .title(" Repair Actions Info "),
            )
            .wrap(Wrap { trim: false });
        frame.render_widget(explanation_para, right_chunks[1]);
    }
}

fn render_rules(frame: &mut Frame<'_>, area: Rect, app: &mut App) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(5)])
        .split(area);

    let rules = &app.status.global_rules;
    let (summary, summary_color) = if rules.consistent {
        (
            "Consistent: all clients contain the same global rules".to_owned(),
            Color::Green,
        )
    } else {
        (
            format!(
                "Mismatch detected: {} distinct readable version(s)",
                rules.distinct_versions
            ),
            Color::Yellow,
        )
    };
    frame.render_widget(
        Paragraph::new(summary)
            .style(
                Style::default()
                    .fg(summary_color)
                    .add_modifier(Modifier::BOLD),
            )
            .block(Block::default().borders(Borders::ALL).title(" Status ")),
        rows[0],
    );

    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(rows[1]);

    let source_items = rules
        .sources
        .iter()
        .map(|source| {
            let (label, color) = if !source.exists {
                ("MISSING", Color::Red)
            } else if !source.readable {
                ("ERROR", Color::Red)
            } else if source.managed_link && source.matches_shared {
                ("MANAGED", Color::Green)
            } else if source.matches_shared {
                ("MATCH", Color::Cyan)
            } else {
                ("DIFF", Color::Yellow)
            };
            ListItem::new(vec![
                Line::from(vec![
                    Span::styled(
                        format!("{:<8}", source.tool.name()),
                        Style::default().add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(format!("[{label}]"), Style::default().fg(color)),
                ]),
                Line::from(Span::styled(
                    source.path.display().to_string(),
                    Style::default().fg(Color::DarkGray),
                )),
            ])
        })
        .collect::<Vec<_>>();

    app.rules_source_list_state
        .select(Some(app.rules_source_index));
    frame.render_stateful_widget(
        List::new(source_items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Client Sources "),
            )
            .highlight_style(
                Style::default()
                    .bg(Color::Blue)
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("> "),
        columns[0],
        &mut app.rules_source_list_state,
    );

    let detail = rules.sources.get(app.rules_source_index);
    let detail_lines = if let Some(source) = detail {
        let mut lines = vec![
            Line::from(vec![
                Span::styled("Path: ", Style::default().add_modifier(Modifier::BOLD)),
                Span::raw(source.path.display().to_string()),
            ]),
            Line::from(format!(
                "Content: {} line(s), {} byte(s)",
                source.lines, source.bytes
            )),
            Line::from(format!(
                "Shared: {} | Link: {}",
                if source.matches_shared {
                    "matching"
                } else {
                    "different"
                },
                if source.managed_link {
                    "managed"
                } else {
                    "independent"
                }
            )),
            Line::from(""),
        ];
        if source.readable {
            lines.extend(source.preview.lines().map(Line::from));
        } else if let Some(error) = &source.error {
            lines.push(Line::from(Span::styled(
                error.clone(),
                Style::default().fg(Color::Red),
            )));
        }
        lines
    } else {
        vec![Line::from("No rule sources found")]
    };
    frame.render_widget(
        Paragraph::new(detail_lines)
            .block(Block::default().borders(Borders::ALL).title(" Preview "))
            .wrap(Wrap { trim: false }),
        columns[1],
    );
}
