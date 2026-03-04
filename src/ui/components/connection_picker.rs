use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::{action::Action, config::ConnectionConfig, event::Event, theme::*};

const FIELD_LABELS: [&str; 6] = ["Name", "Host", "Port", "Database", "Username", "Password"];
const MODAL_WIDTH: u16 = 52;

pub struct ConnectionPicker {
    pub connections: Vec<ConnectionConfig>,
    list_state: ListState,
    mode: PickerMode,
    form: ConnectionForm,
    pub status: Option<String>,
    pub connecting: bool,
}

#[derive(PartialEq)]
enum PickerMode {
    List,
    Form,
}

struct ConnectionForm {
    fields: [String; 6],
    focused: usize,
}

impl ConnectionForm {
    fn new() -> Self {
        Self {
            fields: [
                String::new(),
                String::from("localhost"),
                String::from("5432"),
                String::new(),
                String::from("postgres"),
                String::new(),
            ],
            focused: 0,
        }
    }

    fn to_config(&self) -> Option<ConnectionConfig> {
        let port = self.fields[2].parse::<u16>().ok()?;
        if self.fields[0].trim().is_empty()
            || self.fields[1].trim().is_empty()
            || self.fields[3].trim().is_empty()
        {
            return None;
        }
        Some(ConnectionConfig {
            name: self.fields[0].trim().to_string(),
            host: self.fields[1].trim().to_string(),
            port,
            database: self.fields[3].trim().to_string(),
            username: self.fields[4].trim().to_string(),
            password: self.fields[5].clone(),
        })
    }
}

impl ConnectionPicker {
    pub fn new(connections: Vec<ConnectionConfig>) -> Self {
        let mut list_state = ListState::default();
        if !connections.is_empty() {
            list_state.select(Some(0));
        }
        Self {
            connections,
            list_state,
            mode: PickerMode::List,
            form: ConnectionForm::new(),
            status: None,
            connecting: false,
        }
    }

    pub fn set_status(&mut self, status: Option<String>) {
        self.status = status;
    }

    pub fn set_connecting(&mut self, connecting: bool) {
        self.connecting = connecting;
    }

    // ── event handling ────────────────────────────────────────────────────────

    pub fn handle_event(&mut self, event: &Event) -> Option<Action> {
        match event {
            Event::Key(key) => match self.mode {
                PickerMode::List => self.handle_list_key(key),
                PickerMode::Form => self.handle_form_key(key),
            },
            _ => None,
        }
    }

    fn handle_list_key(&mut self, key: &crossterm::event::KeyEvent) -> Option<Action> {
        if self.connecting {
            return None;
        }
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                self.status = None;
                self.select_next();
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.status = None;
                self.select_prev();
            }
            KeyCode::Enter => {
                if let Some(i) = self.list_state.selected() {
                    if let Some(cfg) = self.connections.get(i) {
                        return Some(Action::AttemptConnect(cfg.clone()));
                    }
                }
            }
            KeyCode::Char('n') => {
                self.status = None;
                self.form = ConnectionForm::new();
                self.mode = PickerMode::Form;
            }
            KeyCode::Char('d') => {
                self.status = None;
                if let Some(i) = self.list_state.selected() {
                    if i < self.connections.len() {
                        self.connections.remove(i);
                        let new_sel = if self.connections.is_empty() {
                            None
                        } else {
                            Some(i.min(self.connections.len() - 1))
                        };
                        self.list_state.select(new_sel);
                        return Some(Action::SaveConnections(self.connections.clone()));
                    }
                }
            }
            KeyCode::Char('q') => return Some(Action::Quit),
            _ => {}
        }
        None
    }

    fn handle_form_key(&mut self, key: &crossterm::event::KeyEvent) -> Option<Action> {
        match key.code {
            KeyCode::Esc => {
                self.status = None;
                self.mode = PickerMode::List;
            }
            KeyCode::Tab => {
                self.form.focused = (self.form.focused + 1) % FIELD_LABELS.len();
            }
            KeyCode::BackTab => {
                self.form.focused =
                    (self.form.focused + FIELD_LABELS.len() - 1) % FIELD_LABELS.len();
            }
            KeyCode::Enter => match self.form.to_config() {
                Some(cfg) => {
                    self.status = None;
                    self.connections.push(cfg);
                    self.list_state.select(Some(self.connections.len() - 1));
                    self.mode = PickerMode::List;
                    return Some(Action::SaveConnections(self.connections.clone()));
                }
                None => {
                    self.status = Some("Name, host, port, and database are required.".into());
                }
            },
            KeyCode::Backspace => {
                self.form.fields[self.form.focused].pop();
            }
            KeyCode::Char(c)
                if key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT =>
            {
                self.form.fields[self.form.focused].push(c);
            }
            _ => {}
        }
        None
    }

    // ── navigation helpers ────────────────────────────────────────────────────

    fn select_next(&mut self) {
        if self.connections.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => (i + 1) % self.connections.len(),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn select_prev(&mut self) {
        if self.connections.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => i.checked_sub(1).unwrap_or(self.connections.len() - 1),
            None => self.connections.len() - 1,
        };
        self.list_state.select(Some(i));
    }

    // ── rendering ─────────────────────────────────────────────────────────────

    pub fn render(&mut self, frame: &mut Frame, area: Rect) {
        let [header_area, list_area, status_area, help_area] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);

        self.render_header(frame, header_area);
        self.render_list(frame, list_area);
        self.render_status(frame, status_area);
        self.render_help(frame, help_area);

        if self.mode == PickerMode::Form {
            self.render_form_modal(frame, area);
        }
    }

    fn render_header(&self, frame: &mut Frame, area: Rect) {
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
                    " connections ",
                    Style::default().fg(MANTLE).bg(BLUE).add_modifier(Modifier::BOLD),
                ),
            ]))
            .style(Style::default().bg(SURFACE0)),
            area,
        );
    }

    fn render_list(&mut self, frame: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = if self.connections.is_empty() {
            vec![ListItem::new(Line::from(Span::styled(
                "  No connections yet — press n to add one.",
                Style::default().fg(OVERLAY0),
            )))]
        } else {
            self.connections
                .iter()
                .map(|c| {
                    ListItem::new(Line::from(vec![
                        Span::raw("  "),
                        Span::styled(
                            format!("{:<22}", c.name),
                            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(
                            format!("{}@{}:{}/{}", c.username, c.host, c.port, c.database),
                            Style::default().fg(SUBTEXT),
                        ),
                    ]))
                })
                .collect()
        };

        let list = List::new(items)
            .highlight_style(
                Style::default()
                    .bg(SURFACE0)
                    .fg(BLUE)
                    .add_modifier(Modifier::BOLD),
            );

        frame.render_stateful_widget(list, area, &mut self.list_state);
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        if let Some(ref msg) = self.status {
            let (fg, bg) = if self.connecting {
                (MANTLE, YELLOW)
            } else {
                (MANTLE, RED)
            };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    format!(" {msg} "),
                    Style::default().fg(fg).bg(bg),
                ))),
                area,
            );
        }
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        let line = if self.connecting {
            Line::from(vec![
                Span::styled(
                    " connecting… ",
                    Style::default().fg(MANTLE).bg(YELLOW),
                ),
            ])
        } else {
            Line::from(vec![
                Span::styled("  ", Style::default().bg(SURFACE0)),
                Span::styled("n", Style::default().fg(YELLOW).bg(SURFACE0)),
                Span::styled(" new  ", Style::default().fg(OVERLAY0).bg(SURFACE0)),
                Span::styled("d", Style::default().fg(YELLOW).bg(SURFACE0)),
                Span::styled(" delete  ", Style::default().fg(OVERLAY0).bg(SURFACE0)),
                Span::styled("enter", Style::default().fg(YELLOW).bg(SURFACE0)),
                Span::styled(" connect  ", Style::default().fg(OVERLAY0).bg(SURFACE0)),
                Span::styled("q", Style::default().fg(YELLOW).bg(SURFACE0)),
                Span::styled(" quit", Style::default().fg(OVERLAY0).bg(SURFACE0)),
            ])
        };
        frame.render_widget(
            Paragraph::new(line).style(Style::default().bg(SURFACE0)),
            area,
        );
    }

    fn render_form_modal(&mut self, frame: &mut Frame, area: Rect) {
        let modal_height = 11u16;
        let modal = centered_rect(MODAL_WIDTH, modal_height, area);

        frame.render_widget(Clear, modal);

        let block = Block::default()
            .title(" New Connection ")
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(BLUE));

        let mut lines: Vec<Line> = Vec::with_capacity(9);
        lines.push(Line::from(""));

        for (i, label) in FIELD_LABELS.iter().enumerate() {
            let raw = &self.form.fields[i];
            let display = if *label == "Password" {
                "•".repeat(raw.len())
            } else {
                raw.clone()
            };

            let focused = i == self.form.focused;
            let cursor = if focused { "▌" } else { " " };
            let display = format!("{display}{cursor}");

            let label_style = if focused {
                Style::default().fg(BLUE)
            } else {
                Style::default().fg(OVERLAY0)
            };
            let value_style = if focused {
                Style::default().fg(TEXT)
            } else {
                Style::default().fg(SUBTEXT)
            };

            lines.push(Line::from(vec![
                Span::styled(format!("  {:<12}", format!("{label}:")), label_style),
                Span::styled(display, value_style),
            ]));
        }

        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled("  tab", Style::default().fg(YELLOW)),
            Span::styled(" next  ", Style::default().fg(OVERLAY0)),
            Span::styled("enter", Style::default().fg(YELLOW)),
            Span::styled(" save  ", Style::default().fg(OVERLAY0)),
            Span::styled("esc", Style::default().fg(YELLOW)),
            Span::styled(" cancel", Style::default().fg(OVERLAY0)),
        ]));

        frame.render_widget(Paragraph::new(lines).block(block), modal);
    }
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    Rect {
        x,
        y,
        width: width.min(area.width),
        height: height.min(area.height),
    }
}
