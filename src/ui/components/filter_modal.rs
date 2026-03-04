use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::{
    event::Event,
    filter::{Connector, FilterOperator, FilterRow},
    theme::*,
    ui::components::dialog::{center_rect, gray_span, hint_span, render_dialog_frame},
};

pub enum FilterModalResult {
    Active,
    Cancelled,
    Confirmed(FilterRow),
    /// Emitted once when transitioning to EnterValue; carries the chosen column name.
    NeedSuggestions(String),
}

enum Step {
    PickField,
    PickOperator,
    EnterValue,
    PickConnector,
}

pub struct FilterModal {
    columns: Vec<(String, String)>, // (name, type_name)
    has_existing_filters: bool,
    step: Step,
    // selection state
    field_list: ListState,
    operator_list: ListState,
    operators: Vec<FilterOperator>,
    // chosen values
    chosen_field: usize,
    chosen_operator: usize,
    value_input: String,
    connector_is_and: bool,
    // intellisense
    suggestions: Vec<String>,
    filtered_suggestions: Vec<String>,
    suggestion_list: ListState,
    suggestion_focus: bool,
}

impl FilterModal {
    pub fn new(columns: Vec<(String, String)>, has_existing_filters: bool) -> Self {
        let operators = FilterOperator::all();
        let mut field_list = ListState::default();
        field_list.select(Some(0));
        let mut operator_list = ListState::default();
        operator_list.select(Some(0));

        Self {
            columns,
            has_existing_filters,
            step: Step::PickField,
            field_list,
            operator_list,
            operators,
            chosen_field: 0,
            chosen_operator: 0,
            value_input: String::new(),
            connector_is_and: true,
            suggestions: vec![],
            filtered_suggestions: vec![],
            suggestion_list: ListState::default(),
            suggestion_focus: false,
        }
    }

    /// Merge new suggestions in; re-filter against the current input.
    pub fn set_suggestions(&mut self, new: Vec<String>) {
        for val in new {
            if !self.suggestions.contains(&val) {
                self.suggestions.push(val);
            }
        }
        self.suggestions.sort();
        self.refilter_suggestions();
    }

    fn refilter_suggestions(&mut self) {
        let input = self.value_input.to_lowercase();
        self.filtered_suggestions = self
            .suggestions
            .iter()
            .filter(|s| s.to_lowercase().contains(&input))
            .cloned()
            .collect();
    }

    // ── event handling ────────────────────────────────────────────────────────

    pub fn handle_event(&mut self, event: &Event) -> FilterModalResult {
        if let Event::Key(key) = event {
            match &self.step {
                Step::PickField => self.handle_pick_field(key.code),
                Step::PickOperator => self.handle_pick_operator(key.code),
                Step::EnterValue => self.handle_enter_value(key.code, key.modifiers),
                Step::PickConnector => self.handle_pick_connector(key.code),
            }
        } else {
            FilterModalResult::Active
        }
    }

    fn handle_pick_field(&mut self, code: KeyCode) -> FilterModalResult {
        match code {
            KeyCode::Char('j') | KeyCode::Down => {
                let n = self.columns.len();
                if n > 0 {
                    let i = self.field_list.selected().unwrap_or(0);
                    self.field_list.select(Some((i + 1).min(n - 1)));
                }
                FilterModalResult::Active
            }
            KeyCode::Char('k') | KeyCode::Up => {
                let i = self.field_list.selected().unwrap_or(0);
                self.field_list.select(Some(i.saturating_sub(1)));
                FilterModalResult::Active
            }
            KeyCode::Enter => {
                self.chosen_field = self.field_list.selected().unwrap_or(0);
                self.step = Step::PickOperator;
                FilterModalResult::Active
            }
            KeyCode::Esc => FilterModalResult::Cancelled,
            _ => FilterModalResult::Active,
        }
    }

    fn handle_pick_operator(&mut self, code: KeyCode) -> FilterModalResult {
        match code {
            KeyCode::Char('j') | KeyCode::Down => {
                let n = self.operators.len();
                if n > 0 {
                    let i = self.operator_list.selected().unwrap_or(0);
                    self.operator_list.select(Some((i + 1).min(n - 1)));
                }
                FilterModalResult::Active
            }
            KeyCode::Char('k') | KeyCode::Up => {
                let i = self.operator_list.selected().unwrap_or(0);
                self.operator_list.select(Some(i.saturating_sub(1)));
                FilterModalResult::Active
            }
            KeyCode::Enter => {
                self.chosen_operator = self.operator_list.selected().unwrap_or(0);
                let op = &self.operators[self.chosen_operator];
                if op.needs_value() {
                    self.value_input.clear();
                    self.suggestions.clear();
                    self.filtered_suggestions.clear();
                    self.suggestion_list = ListState::default();
                    self.suggestion_focus = false;
                    self.step = Step::EnterValue;
                    let col = self.columns[self.chosen_field].0.clone();
                    return FilterModalResult::NeedSuggestions(col);
                } else if self.has_existing_filters {
                    self.step = Step::PickConnector;
                } else {
                    return self.build_result();
                }
                FilterModalResult::Active
            }
            KeyCode::Esc => {
                self.step = Step::PickField;
                FilterModalResult::Active
            }
            _ => FilterModalResult::Active,
        }
    }

    fn handle_enter_value(&mut self, code: KeyCode, modifiers: KeyModifiers) -> FilterModalResult {
        if self.suggestion_focus {
            return self.handle_suggestion_nav(code);
        }
        match code {
            KeyCode::Enter => {
                if self.has_existing_filters {
                    self.step = Step::PickConnector;
                    FilterModalResult::Active
                } else {
                    self.build_result()
                }
            }
            KeyCode::Esc => {
                self.step = Step::PickOperator;
                FilterModalResult::Active
            }
            KeyCode::Backspace => {
                if modifiers.contains(KeyModifiers::CONTROL) {
                    self.value_input.clear();
                } else {
                    self.value_input.pop();
                }
                self.refilter_suggestions();
                FilterModalResult::Active
            }
            KeyCode::Char(c) => {
                self.value_input.push(c);
                self.refilter_suggestions();
                FilterModalResult::Active
            }
            KeyCode::Tab | KeyCode::Down => {
                if !self.filtered_suggestions.is_empty() {
                    self.suggestion_focus = true;
                    self.suggestion_list.select(Some(0));
                }
                FilterModalResult::Active
            }
            _ => FilterModalResult::Active,
        }
    }

    fn handle_suggestion_nav(&mut self, code: KeyCode) -> FilterModalResult {
        match code {
            KeyCode::Char('j') | KeyCode::Down | KeyCode::Tab => {
                let n = self.filtered_suggestions.len();
                if n > 0 {
                    let i = self.suggestion_list.selected().unwrap_or(0);
                    self.suggestion_list.select(Some((i + 1).min(n - 1)));
                }
                FilterModalResult::Active
            }
            KeyCode::Char('k') | KeyCode::Up => {
                let i = self.suggestion_list.selected().unwrap_or(0);
                if i == 0 {
                    self.suggestion_focus = false;
                    self.suggestion_list.select(None);
                } else {
                    self.suggestion_list.select(Some(i - 1));
                }
                FilterModalResult::Active
            }
            KeyCode::Enter => {
                if let Some(idx) = self.suggestion_list.selected() {
                    if let Some(val) = self.filtered_suggestions.get(idx).cloned() {
                        self.value_input = val;
                        self.suggestion_focus = false;
                        self.suggestion_list.select(None);
                        if self.has_existing_filters {
                            self.step = Step::PickConnector;
                            FilterModalResult::Active
                        } else {
                            self.build_result()
                        }
                    } else {
                        FilterModalResult::Active
                    }
                } else {
                    FilterModalResult::Active
                }
            }
            KeyCode::Esc => {
                self.suggestion_focus = false;
                self.suggestion_list.select(None);
                FilterModalResult::Active
            }
            _ => FilterModalResult::Active,
        }
    }

    fn handle_pick_connector(&mut self, code: KeyCode) -> FilterModalResult {
        match code {
            KeyCode::Left | KeyCode::Char('h') => {
                self.connector_is_and = true;
                FilterModalResult::Active
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.connector_is_and = false;
                FilterModalResult::Active
            }
            KeyCode::Char(' ') | KeyCode::Tab => {
                self.connector_is_and = !self.connector_is_and;
                FilterModalResult::Active
            }
            KeyCode::Enter => self.build_result(),
            KeyCode::Esc => {
                let op = &self.operators[self.chosen_operator];
                if op.needs_value() {
                    self.step = Step::EnterValue;
                } else {
                    self.step = Step::PickOperator;
                }
                FilterModalResult::Active
            }
            _ => FilterModalResult::Active,
        }
    }

    fn build_result(&self) -> FilterModalResult {
        let field = self.columns[self.chosen_field].0.clone();
        let operator = self.operators[self.chosen_operator].clone();
        let value = if operator.needs_value() {
            self.value_input.clone()
        } else {
            String::new()
        };
        let connector = if self.connector_is_and {
            Connector::And
        } else {
            Connector::Or
        };
        FilterModalResult::Confirmed(FilterRow {
            field,
            operator,
            value,
            connector,
        })
    }

    // ── rendering ─────────────────────────────────────────────────────────────

    pub fn render(&mut self, frame: &mut Frame, area: Rect) {
        let sugg_lines = match &self.step {
            Step::EnterValue => self.filtered_suggestions.len().min(6),
            _ => 0,
        };
        let (title, content_height) = match &self.step {
            Step::PickField => (
                "Filter: choose column",
                (self.columns.len() + 4).min(area.height as usize - 4),
            ),
            Step::PickOperator => (
                "Filter: choose operator",
                (self.operators.len() + 4).min(area.height as usize - 4),
            ),
            Step::EnterValue => ("Filter: enter value", 7 + sugg_lines),
            Step::PickConnector => ("Filter: chain operator", 7),
        };

        let modal_width = 50u16.min(area.width.saturating_sub(4));
        let modal_height = (content_height as u16 + 2).min(area.height.saturating_sub(2));
        let modal_area = center_rect(modal_width, modal_height, area);
        let inner = render_dialog_frame(frame, modal_area, title, BLUE);

        match &self.step {
            Step::PickField => self.render_field_picker(frame, inner),
            Step::PickOperator => self.render_operator_picker(frame, inner),
            Step::EnterValue => self.render_value_input(frame, inner),
            Step::PickConnector => self.render_connector_picker(frame, inner),
        }
    }

    fn render_field_picker(&mut self, frame: &mut Frame, area: Rect) {
        let [list_area, hint_area] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);

        let items: Vec<ListItem> = self
            .columns
            .iter()
            .map(|(name, typ)| {
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{:<20}", name), Style::default().fg(TEXT)),
                    Span::styled(typ.clone(), Style::default().fg(OVERLAY0)),
                ]))
            })
            .collect();

        let list = List::new(items).highlight_style(
            Style::default().bg(SURFACE1).add_modifier(Modifier::BOLD),
        );

        frame.render_stateful_widget(list, list_area, &mut self.field_list);

        frame.render_widget(
            Paragraph::new(Line::from(vec![
                hint_span("j/k"),
                gray_span(" navigate  "),
                hint_span("enter"),
                gray_span(" select  "),
                hint_span("esc"),
                gray_span(" cancel"),
            ])),
            hint_area,
        );
    }

    fn render_operator_picker(&mut self, frame: &mut Frame, area: Rect) {
        let field_name = &self.columns[self.chosen_field].0;

        let [label_area, list_area, hint_area] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(area);

        frame.render_widget(
            Paragraph::new(Line::from(vec![
                gray_span("Field: "),
                Span::styled(field_name.clone(), Style::default().fg(YELLOW)),
            ])),
            label_area,
        );

        let items: Vec<ListItem> = self
            .operators
            .iter()
            .map(|op| ListItem::new(Span::styled(op.label(), Style::default().fg(TEXT))))
            .collect();

        let list = List::new(items).highlight_style(
            Style::default().bg(SURFACE1).add_modifier(Modifier::BOLD),
        );

        frame.render_stateful_widget(list, list_area, &mut self.operator_list);

        frame.render_widget(
            Paragraph::new(Line::from(vec![
                hint_span("j/k"),
                gray_span(" navigate  "),
                hint_span("enter"),
                gray_span(" select  "),
                hint_span("esc"),
                gray_span(" back"),
            ])),
            hint_area,
        );
    }

    fn render_value_input(&mut self, frame: &mut Frame, area: Rect) {
        let field = &self.columns[self.chosen_field].0;
        let op = &self.operators[self.chosen_operator];
        let sugg_count = self.filtered_suggestions.len().min(6) as u16;

        let constraints = if sugg_count > 0 {
            vec![
                Constraint::Length(1), // label
                Constraint::Length(1), // gap
                Constraint::Length(1), // input
                Constraint::Length(sugg_count), // suggestions
                Constraint::Fill(1),   // spacer
                Constraint::Length(1), // hint
            ]
        } else {
            vec![
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Fill(1),
                Constraint::Length(1),
            ]
        };

        let chunks = Layout::vertical(constraints).split(area);

        let (label_area, input_area, sugg_area, hint_area) = if sugg_count > 0 {
            (chunks[0], chunks[2], Some(chunks[3]), chunks[5])
        } else {
            (chunks[0], chunks[2], None, chunks[4])
        };

        frame.render_widget(
            Paragraph::new(Line::from(vec![
                gray_span("Filter: "),
                Span::styled(field.clone(), Style::default().fg(YELLOW)),
                gray_span(" "),
                Span::styled(op.label(), Style::default().fg(TEAL)),
            ])),
            label_area,
        );

        let input_style = if self.suggestion_focus {
            Style::default().fg(OVERLAY0)
        } else {
            Style::default().fg(TEXT)
        };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                gray_span("Value:  "),
                Span::styled(
                    format!("{}{}", self.value_input, if !self.suggestion_focus { "_" } else { "" }),
                    input_style,
                ),
            ])),
            input_area,
        );

        if let Some(sa) = sugg_area {
            let items: Vec<ListItem> = self
                .filtered_suggestions
                .iter()
                .take(6)
                .map(|s| {
                    ListItem::new(Span::styled(
                        format!("  {}", s),
                        Style::default().fg(SUBTEXT),
                    ))
                })
                .collect();
            let list = List::new(items).highlight_style(
                Style::default()
                    .fg(MANTLE)
                    .bg(BLUE)
                    .add_modifier(Modifier::BOLD),
            );
            frame.render_stateful_widget(list, sa, &mut self.suggestion_list);
        }

        let hint = if self.suggestion_focus {
            Line::from(vec![
                hint_span("↑"),
                gray_span(" back to input  "),
                hint_span("enter"),
                gray_span(" use value  "),
                hint_span("esc"),
                gray_span(" cancel focus"),
            ])
        } else if sugg_count > 0 {
            Line::from(vec![
                hint_span("tab/↓"),
                gray_span(" suggestions  "),
                hint_span("enter"),
                gray_span(" confirm  "),
                hint_span("esc"),
                gray_span(" back"),
            ])
        } else {
            Line::from(vec![
                hint_span("enter"),
                gray_span(" confirm  "),
                hint_span("esc"),
                gray_span(" back"),
            ])
        };
        frame.render_widget(Paragraph::new(hint), hint_area);
    }

    fn render_connector_picker(&mut self, frame: &mut Frame, area: Rect) {
        let field = &self.columns[self.chosen_field].0;
        let op = &self.operators[self.chosen_operator];

        let [label_area, _, connector_area, _, hint_area] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(area);

        let label = if op.needs_value() {
            format!("{} {} \"{}\"", field, op.label(), self.value_input)
        } else {
            format!("{} {}", field, op.label())
        };

        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(label, Style::default().fg(TEXT)))),
            label_area,
        );

        let (and_style, or_style) = if self.connector_is_and {
            (
                Style::default()
                    .fg(MANTLE)
                    .bg(TEAL)
                    .add_modifier(Modifier::BOLD),
                Style::default().fg(OVERLAY0),
            )
        } else {
            (
                Style::default().fg(OVERLAY0),
                Style::default()
                    .fg(MANTLE)
                    .bg(TEAL)
                    .add_modifier(Modifier::BOLD),
            )
        };

        frame.render_widget(
            Paragraph::new(Line::from(vec![
                gray_span("Chain: "),
                Span::styled(" AND ", and_style),
                Span::raw("  "),
                Span::styled(" OR ", or_style),
            ])),
            connector_area,
        );

        frame.render_widget(
            Paragraph::new(Line::from(vec![
                hint_span("←/→"),
                gray_span(" switch  "),
                hint_span("enter"),
                gray_span(" confirm  "),
                hint_span("esc"),
                gray_span(" back"),
            ]))
            .alignment(Alignment::Left),
            hint_area,
        );
    }
}
