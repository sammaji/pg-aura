use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style},
    text::Span,
    widgets::{Block, BorderType, Borders, Clear},
};

use crate::theme::*;

/// Centre a rect of the given dimensions within `area`.
pub fn center_rect(width: u16, height: u16, area: Rect) -> Rect {
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    Rect::new(x, y, width.min(area.width), height.min(area.height))
}

/// Renders a themed dialog frame (Clear + dark rounded block) and returns the inner area.
pub fn render_dialog_frame(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    border_color: Color,
) -> Rect {
    frame.render_widget(Clear, area);
    let block = Block::default()
        .title(format!(" {} ", title.trim()))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(MANTLE));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// Keybinding label span — themed accent color.
pub fn hint_span(s: &'static str) -> Span<'static> {
    Span::styled(s, Style::default().fg(BLUE))
}

/// Descriptive text span — muted.
pub fn gray_span(s: &'static str) -> Span<'static> {
    Span::styled(s, Style::default().fg(OVERLAY0))
}
