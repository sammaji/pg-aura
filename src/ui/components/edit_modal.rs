use crossterm::event::KeyCode;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};

use crate::{
    event::Event,
    theme::*,
    ui::components::dialog::{center_rect, render_dialog_frame},
};

pub enum EditModalResult {
    Active,
    Cancelled,
    Confirmed { col: String, new_value: String },
}

enum EditState {
    Editing,
    Confirming,
}

pub struct EditModal {
    schema: String,
    table: String,
    pk_values: Vec<(String, String)>,
    col: String,
    current_value: String,
    pub input: String,
    state: EditState,
    /// Current scroll offset for the content area.
    scroll: u16,
    /// Max scroll allowed — updated each render so PageUp works correctly even
    /// when the user was previously auto-scrolled to the end (scroll == u16::MAX).
    max_scroll: u16,
}

impl EditModal {
    pub fn new(
        schema: String,
        table: String,
        pk_values: Vec<(String, String)>,
        col: String,
        current_value: String,
    ) -> Self {
        let input = if current_value == "null" {
            String::new()
        } else {
            current_value.clone()
        };
        Self {
            schema,
            table,
            pk_values,
            col,
            current_value,
            input,
            state: EditState::Editing,
            // u16::MAX = "pin to bottom"; clamped to real max_scroll in render.
            scroll: u16::MAX,
            max_scroll: 0,
        }
    }

    pub fn pk_values(&self) -> &[(String, String)] {
        &self.pk_values
    }

    pub fn handle_event(&mut self, event: &Event) -> EditModalResult {
        if let Event::Key(key) = event {
            match self.state {
                EditState::Editing => match key.code {
                    KeyCode::Enter => {
                        self.state = EditState::Confirming;
                        self.scroll = 0;
                        EditModalResult::Active
                    }
                    KeyCode::Esc => EditModalResult::Cancelled,
                    KeyCode::Backspace => {
                        self.input.pop();
                        self.scroll = u16::MAX; // re-pin to end after edit
                        EditModalResult::Active
                    }
                    KeyCode::Char(c) => {
                        self.input.push(c);
                        self.scroll = u16::MAX; // re-pin to end after edit
                        EditModalResult::Active
                    }
                    KeyCode::PageUp => {
                        // Resolve the sentinel first so one PageUp from "end" is
                        // meaningful instead of requiring hundreds of presses.
                        self.scroll = self.scroll.min(self.max_scroll).saturating_sub(5);
                        EditModalResult::Active
                    }
                    KeyCode::PageDown => {
                        self.scroll =
                            self.scroll.min(self.max_scroll).saturating_add(5).min(self.max_scroll);
                        EditModalResult::Active
                    }
                    _ => EditModalResult::Active,
                },
                EditState::Confirming => match key.code {
                    KeyCode::Char('y') => EditModalResult::Confirmed {
                        col: self.col.clone(),
                        new_value: self.input.clone(),
                    },
                    KeyCode::Char('n') | KeyCode::Esc => {
                        self.state = EditState::Editing;
                        self.scroll = u16::MAX; // return to end of input
                        EditModalResult::Active
                    }
                    KeyCode::PageUp => {
                        self.scroll = self.scroll.min(self.max_scroll).saturating_sub(5);
                        EditModalResult::Active
                    }
                    KeyCode::PageDown => {
                        self.scroll =
                            self.scroll.min(self.max_scroll).saturating_add(5).min(self.max_scroll);
                        EditModalResult::Active
                    }
                    _ => EditModalResult::Active,
                },
            }
        } else {
            EditModalResult::Active
        }
    }

    fn build_sql(&self) -> String {
        let set_val = self.input.replace('\'', "''");
        let mut sql = format!(
            "UPDATE \"{}\".\"{}\" SET \"{}\" = '{}'",
            self.schema, self.table, self.col, set_val
        );
        if !self.pk_values.is_empty() {
            let where_parts: Vec<String> = self
                .pk_values
                .iter()
                .map(|(k, v)| format!("\"{}\" = '{}'", k, v.replace('\'', "''")))
                .collect();
            sql.push_str(" WHERE ");
            sql.push_str(&where_parts.join(" AND "));
        }
        sql
    }

    pub fn render(&mut self, frame: &mut Frame, area: Rect) {
        // Fill most of the screen so long values have room to breathe.
        let modal_width = area.width.saturating_sub(6).max(40);
        let modal_height = area.height.saturating_sub(4).max(10);
        let modal_area = center_rect(modal_width, modal_height, area);

        let title = match self.state {
            EditState::Editing => format!("Edit: {}", self.col),
            EditState::Confirming => "Confirm update".to_string(),
        };
        let inner = render_dialog_frame(frame, modal_area, &title, YELLOW);

        match self.state {
            EditState::Editing => self.render_editing(frame, inner),
            EditState::Confirming => {
                let sql = self.build_sql();
                self.render_confirming(frame, inner, &sql);
            }
        }
    }

    fn render_editing(&mut self, frame: &mut Frame, area: Rect) {
        let [header_area, sep_area, content_area, hint_area] = Layout::vertical([
            Constraint::Length(1), // column name + was value
            Constraint::Length(1), // separator line
            Constraint::Fill(1),   // scrollable input
            Constraint::Length(1), // hints
        ])
        .areas(area);

        // Header: column name and the original value (truncated to fit).
        let label_prefix = "col: ";
        let was_prefix = "  was: ";
        let reserved = label_prefix.len() + self.col.len() + was_prefix.len() + 1;
        let was_max = (area.width as usize).saturating_sub(reserved);
        let was_display = truncate_to(&self.current_value, was_max);
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(label_prefix, Style::default().fg(OVERLAY0)),
                Span::styled(self.col.clone(), Style::default().fg(YELLOW)),
                Span::styled(was_prefix, Style::default().fg(OVERLAY0)),
                Span::styled(was_display, Style::default().fg(SUBTEXT)),
            ])),
            header_area,
        );

        // Separator.
        frame.render_widget(
            Paragraph::new(Span::styled(
                "─".repeat(area.width as usize),
                Style::default().fg(SURFACE1),
            )),
            sep_area,
        );

        // Scrollable input area — text wraps, cursor shown at end.
        let display_text = format!("{}_", self.input);
        let total_lines = wrapped_line_count(&display_text, content_area.width);
        let visible_lines = content_area.height;
        self.max_scroll = total_lines.saturating_sub(visible_lines);
        let scroll = self.scroll.min(self.max_scroll);

        frame.render_widget(
            Paragraph::new(display_text)
                .style(Style::default().fg(TEXT))
                .wrap(Wrap { trim: false })
                .scroll((scroll, 0)),
            content_area,
        );

        // Hints — show scroll hint only when content overflows.
        let mut spans: Vec<Span> = Vec::new();
        if total_lines > visible_lines {
            spans.push(Span::styled("PgUp/Dn", Style::default().fg(BLUE)));
            spans.push(Span::styled(" scroll  ", Style::default().fg(OVERLAY0)));
        }
        spans.extend([
            Span::styled("enter", Style::default().fg(BLUE)),
            Span::styled(" confirm  ", Style::default().fg(OVERLAY0)),
            Span::styled("esc", Style::default().fg(BLUE)),
            Span::styled(" cancel", Style::default().fg(OVERLAY0)),
        ]);
        frame.render_widget(Paragraph::new(Line::from(spans)), hint_area);
    }

    fn render_confirming(&mut self, frame: &mut Frame, area: Rect, sql: &str) {
        let [content_area, hint_area] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);

        let total_lines = wrapped_line_count(sql, content_area.width);
        let visible_lines = content_area.height;
        self.max_scroll = total_lines.saturating_sub(visible_lines);
        let scroll = self.scroll.min(self.max_scroll);

        frame.render_widget(
            Paragraph::new(sql.to_string())
                .style(Style::default().fg(TEXT).add_modifier(Modifier::BOLD))
                .wrap(Wrap { trim: false })
                .scroll((scroll, 0)),
            content_area,
        );

        let mut spans: Vec<Span> = Vec::new();
        if total_lines > visible_lines {
            spans.push(Span::styled("PgUp/Dn", Style::default().fg(BLUE)));
            spans.push(Span::styled(" scroll  ", Style::default().fg(OVERLAY0)));
        }
        spans.extend([
            Span::styled("y", Style::default().fg(GREEN)),
            Span::styled(" execute  ", Style::default().fg(OVERLAY0)),
            Span::styled("n", Style::default().fg(BLUE)),
            Span::styled(" back", Style::default().fg(OVERLAY0)),
        ]);
        frame.render_widget(Paragraph::new(Line::from(spans)), hint_area);
    }
}

/// Count how many terminal lines `text` occupies when wrapped at `width`.
fn wrapped_line_count(text: &str, width: u16) -> u16 {
    if width == 0 {
        return 1;
    }
    let w = width as usize;
    let mut count: u16 = 0;
    for line in text.lines() {
        let chars = line.chars().count();
        count += ((chars + w - 1) / w).max(1) as u16;
    }
    // A trailing newline adds one more blank line.
    if text.ends_with('\n') || text.is_empty() {
        count += 1;
    }
    count
}

/// Truncate `s` to at most `max_chars`, appending `…` if truncated.
fn truncate_to(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        // There were more characters — replace the last char with ellipsis.
        let mut t = head;
        t.pop();
        t.push('…');
        t
    } else {
        head
    }
}
