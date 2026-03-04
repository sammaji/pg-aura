use crossterm::event::KeyCode;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::{
    event::Event,
    filter::FilterRow,
    saved_views::SavedView,
    theme::*,
    ui::components::dialog::{center_rect, render_dialog_frame},
};

pub enum SavedViewsResult {
    Active,
    Closed,
    Apply(Vec<FilterRow>),
    SaveAs(String),
    /// View name to delete (looked up by schema+table+name in App).
    Delete(String),
}

enum Mode {
    List,
    Save,
}

pub struct SavedViewsModal {
    views: Vec<(usize, SavedView)>,
    list_state: ListState,
    mode: Mode,
    name_input: String,
}

impl SavedViewsModal {
    pub fn new(views: Vec<(usize, SavedView)>) -> Self {
        let mut list_state = ListState::default();
        if !views.is_empty() {
            list_state.select(Some(0));
        }
        Self {
            views,
            list_state,
            mode: Mode::List,
            name_input: String::new(),
        }
    }

    pub fn new_save_mode(views: Vec<(usize, SavedView)>) -> Self {
        let mut modal = Self::new(views);
        modal.mode = Mode::Save;
        modal
    }

    pub fn handle_event(&mut self, event: &Event) -> SavedViewsResult {
        if let Event::Key(key) = event {
            match self.mode {
                Mode::List => self.handle_list(key.code),
                Mode::Save => self.handle_save(key.code),
            }
        } else {
            SavedViewsResult::Active
        }
    }

    fn handle_list(&mut self, code: KeyCode) -> SavedViewsResult {
        match code {
            KeyCode::Char('j') | KeyCode::Down => {
                let n = self.views.len();
                if n > 0 {
                    let i = self.list_state.selected().unwrap_or(0);
                    self.list_state.select(Some((i + 1).min(n - 1)));
                }
                SavedViewsResult::Active
            }
            KeyCode::Char('k') | KeyCode::Up => {
                let i = self.list_state.selected().unwrap_or(0);
                self.list_state.select(Some(i.saturating_sub(1)));
                SavedViewsResult::Active
            }
            KeyCode::Enter => {
                if let Some(idx) = self.list_state.selected() {
                    if let Some((_, view)) = self.views.get(idx) {
                        return SavedViewsResult::Apply(view.filters.clone());
                    }
                }
                SavedViewsResult::Active
            }
            KeyCode::Char('d') => {
                if let Some(idx) = self.list_state.selected() {
                    if let Some((_, view)) = self.views.get(idx) {
                        let name = view.name.clone();
                        self.views.remove(idx);
                        if !self.views.is_empty() {
                            let new_sel = idx.min(self.views.len() - 1);
                            self.list_state.select(Some(new_sel));
                        } else {
                            self.list_state.select(None);
                        }
                        return SavedViewsResult::Delete(name);
                    }
                }
                SavedViewsResult::Active
            }
            KeyCode::Char('n') => {
                self.mode = Mode::Save;
                self.name_input.clear();
                SavedViewsResult::Active
            }
            KeyCode::Esc => SavedViewsResult::Closed,
            _ => SavedViewsResult::Active,
        }
    }

    fn handle_save(&mut self, code: KeyCode) -> SavedViewsResult {
        match code {
            KeyCode::Enter => {
                if !self.name_input.is_empty() {
                    SavedViewsResult::SaveAs(self.name_input.clone())
                } else {
                    SavedViewsResult::Active
                }
            }
            KeyCode::Esc => {
                self.mode = Mode::List;
                SavedViewsResult::Active
            }
            KeyCode::Backspace => {
                self.name_input.pop();
                SavedViewsResult::Active
            }
            KeyCode::Char(c) => {
                self.name_input.push(c);
                SavedViewsResult::Active
            }
            _ => SavedViewsResult::Active,
        }
    }

    pub fn render(&mut self, frame: &mut Frame, area: Rect) {
        let modal_width = 50u16.min(area.width.saturating_sub(4));
        let raw_h = match self.mode {
            Mode::List => (self.views.len() + 6).max(8).min(20) as u16,
            Mode::Save => 8,
        };
        let modal_height = raw_h.min(area.height.saturating_sub(2));
        let modal_area = center_rect(modal_width, modal_height, area);

        let title = match self.mode {
            Mode::List => "Saved Views",
            Mode::Save => "Save View",
        };
        let inner = render_dialog_frame(frame, modal_area, title, TEAL);

        match self.mode {
            Mode::List => self.render_list(frame, inner),
            Mode::Save => self.render_save(frame, inner),
        }
    }

    fn render_list(&mut self, frame: &mut Frame, area: Rect) {
        let [list_area, hint_area] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);

        if self.views.is_empty() {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    "No saved views for this table",
                    Style::default().fg(OVERLAY0),
                ))),
                list_area,
            );
        } else {
            let items: Vec<ListItem> = self
                .views
                .iter()
                .map(|(_, v)| {
                    ListItem::new(Span::styled(v.name.clone(), Style::default().fg(TEXT)))
                })
                .collect();
            let list = List::new(items).highlight_style(
                Style::default().bg(SURFACE1).add_modifier(Modifier::BOLD),
            );
            frame.render_stateful_widget(list, list_area, &mut self.list_state);
        }

        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("enter", Style::default().fg(BLUE)),
                Span::styled(" apply  ", Style::default().fg(OVERLAY0)),
                Span::styled("n", Style::default().fg(BLUE)),
                Span::styled(" save  ", Style::default().fg(OVERLAY0)),
                Span::styled("d", Style::default().fg(RED)),
                Span::styled(" delete  ", Style::default().fg(OVERLAY0)),
                Span::styled("esc", Style::default().fg(BLUE)),
                Span::styled(" close", Style::default().fg(OVERLAY0)),
            ])),
            hint_area,
        );
    }

    fn render_save(&mut self, frame: &mut Frame, area: Rect) {
        let [_, input_area, _, hint_area] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(area);

        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("Name: ", Style::default().fg(OVERLAY0)),
                Span::styled(
                    format!("{}_", self.name_input),
                    Style::default().fg(TEXT),
                ),
            ])),
            input_area,
        );

        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("enter", Style::default().fg(BLUE)),
                Span::styled(" save  ", Style::default().fg(OVERLAY0)),
                Span::styled("esc", Style::default().fg(BLUE)),
                Span::styled(" back", Style::default().fg(OVERLAY0)),
            ])),
            hint_area,
        );
    }
}
