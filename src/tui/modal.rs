use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use super::app::{ActiveModal, App};

pub fn centered_rect_fixed(width: u16, height: u16, r: Rect) -> Rect {
    let x = if r.width > width {
        (r.width - width) / 2
    } else {
        0
    };
    let y = if r.height > height {
        (r.height - height) / 2
    } else {
        0
    };
    Rect::new(
        r.x + x,
        r.y + y,
        std::cmp::min(width, r.width),
        std::cmp::min(height, r.height),
    )
}

pub fn render_modal(frame: &mut Frame<'_>, app: &App) {
    let area = frame.area();
    match &app.active_modal {
        ActiveModal::None => {}

        ActiveModal::DeleteConfirm {
            kind,
            name,
            is_disabled,
        } => {
            let loc = if *is_disabled { "disabled " } else { "active " };
            render_confirm_modal(
                frame,
                area,
                " Delete Entry ",
                &format!(
                    "Permanently delete {}{} entry `{}`? This CANNOT be undone!",
                    loc, kind, name
                ),
            );
        }
        ActiveModal::RuleSourceConfirm { tool } => {
            render_confirm_modal(
                frame,
                area,
                " Select Global Rules Source ",
                &format!(
                    "Use {} as the source of truth? The shared AGENTS.md will be replaced, and all three clients will be linked to it.",
                    tool.name()
                ),
            );
        }
        ActiveModal::Message {
            title,
            message,
            is_error,
        } => {
            let block_area = centered_rect_fixed(60, 12, area);
            frame.render_widget(Clear, block_area);

            let border_color = if *is_error { Color::Red } else { Color::Green };
            let block = Block::default()
                .title(format!(" {title} "))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(border_color));
            let inner_area = block.inner(block_area);
            frame.render_widget(block, block_area);

            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(6), Constraint::Length(2)])
                .split(inner_area);

            let msg_para = Paragraph::new(message.as_str()).wrap(Wrap { trim: false });
            frame.render_widget(msg_para, chunks[0]);

            let dismiss_para = Paragraph::new("Press Enter or Esc to dismiss")
                .alignment(ratatui::layout::Alignment::Center)
                .block(
                    Block::default()
                        .borders(Borders::TOP)
                        .border_style(Style::default().fg(Color::DarkGray)),
                );
            frame.render_widget(dismiss_para, chunks[1]);
        }
    }
}

fn render_confirm_modal(frame: &mut Frame<'_>, area: Rect, title: &str, question: &str) {
    let block_area = centered_rect_fixed(50, 10, area);
    frame.render_widget(Clear, block_area);

    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Magenta));
    let inner_area = block.inner(block_area);
    frame.render_widget(block, block_area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(4), Constraint::Length(3)])
        .split(inner_area);

    let question_para = Paragraph::new(question).wrap(Wrap { trim: true });
    frame.render_widget(question_para, chunks[0]);

    let buttons = Paragraph::new("Enter = Confirm | Esc = Cancel")
        .alignment(ratatui::layout::Alignment::Center)
        .block(
            Block::default()
                .borders(Borders::TOP)
                .border_style(Style::default().fg(Color::DarkGray)),
        );
    frame.render_widget(buttons, chunks[1]);
}
