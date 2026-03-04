use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::theme::*;

pub struct TopBar<'a> {
    pub conn: &'a str,
    pub panel_label: &'a str,
}

impl<'a> TopBar<'a> {
    pub fn render(&self, frame: &mut Frame, area: Rect) {
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    "  pg-aura ",
                    Style::default()
                        .fg(MANTLE)
                        .bg(GREEN)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    self.panel_label,
                    Style::default()
                        .fg(MANTLE)
                        .bg(BLUE)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled("  ", Style::default().bg(SURFACE0)),
                Span::styled(self.conn, Style::default().fg(SUBTEXT).bg(SURFACE0)),
            ]))
            .style(Style::default().bg(SURFACE0)),
            area,
        );
    }
}
