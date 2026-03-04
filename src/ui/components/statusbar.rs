use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::theme::*;

pub struct StatusBar<'a> {
    pub panel_label: &'a str,
    pub hints: &'a [(&'a str, &'a str)],
}

impl<'a> StatusBar<'a> {
    pub fn render(&self, frame: &mut Frame, area: Rect) {
        let mut spans = vec![
            Span::styled(
                self.panel_label,
                Style::default()
                    .fg(MANTLE)
                    .bg(BLUE)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("  ", Style::default().bg(SURFACE0)),
        ];

        for (i, (key, desc)) in self.hints.iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled("  ", Style::default().bg(SURFACE0)));
            }
            spans.push(Span::styled(*key, Style::default().fg(YELLOW).bg(SURFACE0)));
            spans.push(Span::styled(
                format!(" {desc}"),
                Style::default().fg(OVERLAY0).bg(SURFACE0),
            ));
        }

        frame.render_widget(
            Paragraph::new(Line::from(spans)).style(Style::default().bg(SURFACE0)),
            area,
        );
    }
}
