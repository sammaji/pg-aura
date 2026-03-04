use std::collections::HashMap;

use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Cell, Padding, Paragraph, Row, Table, TableState},
};

/// Fixed display width for every column (chars).
const COL_WIDTH: u16 = 20;

use crate::{
    action::Action,
    db::introspect::TableData,
    event::Event,
    filter::{Connector, FilterRow},
    saved_views::SavedView,
    theme::*,
    ui::components::{
        edit_modal::{EditModal, EditModalResult},
        filter_modal::{FilterModal, FilterModalResult},
        saved_views_modal::{SavedViewsModal, SavedViewsResult},
    },
};

pub struct TableView {
    pub loading: bool,
    schema: String,
    table: String,
    columns: Vec<String>,
    col_types: Vec<String>,
    rows: Vec<Vec<Option<String>>>,
    table_state: TableState,
    col_offset: usize, // focused column cursor
    col_scroll: usize, // leftmost visible column (viewport start)
    // Filter state
    filters: Vec<FilterRow>,
    filter_modal: Option<FilterModal>,
    // Intellisense cache
    col_suggestions: HashMap<String, Vec<String>>,
    // Saved views modal
    saved_views_modal: Option<SavedViewsModal>,
    // Field preview
    preview_open: bool,
    preview_scroll: usize,
    // Edit modal
    pk_cols: Vec<String>,
    edit_modal: Option<EditModal>,
    // Temporary status message
    status_message: Option<String>,
}

impl TableView {
    pub fn new() -> Self {
        Self {
            loading: false,
            schema: String::new(),
            table: String::new(),
            columns: vec![],
            col_types: vec![],
            rows: vec![],
            table_state: TableState::default(),
            col_offset: 0,
            col_scroll: 0,
            filters: vec![],
            filter_modal: None,
            col_suggestions: HashMap::new(),
            saved_views_modal: None,
            preview_open: false,
            preview_scroll: 0,
            pk_cols: vec![],
            edit_modal: None,
            status_message: None,
        }
    }

    pub fn start_loading(&mut self, schema: String, table: String) {
        self.loading = true;
        self.schema = schema;
        self.table = table;
        self.columns = vec![];
        self.col_types = vec![];
        self.rows = vec![];
        self.pk_cols = vec![];
        self.table_state = TableState::default();
        self.col_offset = 0;
        self.col_scroll = 0;
        self.filters = vec![];
        self.filter_modal = None;
        self.col_suggestions = HashMap::new();
        self.saved_views_modal = None;
        self.edit_modal = None;
        self.preview_open = false;
        self.preview_scroll = 0;
        self.status_message = None;
    }

    pub fn start_refresh(&mut self, filters: Vec<FilterRow>) {
        self.loading = true;
        self.rows = vec![];
        self.table_state = TableState::default();
        self.filters = filters;
        self.preview_scroll = 0;
    }

    pub fn set_data(&mut self, data: TableData) {
        self.loading = false;
        self.columns = data.columns;
        self.col_types = data.col_types;
        self.rows = data.rows;
        self.pk_cols = data.pk_cols;
        self.col_suggestions = HashMap::new();
        if !self.rows.is_empty() {
            self.table_state.select(Some(0));
        }
    }

    pub fn filters(&self) -> &[FilterRow] {
        &self.filters
    }

    pub fn set_column_suggestions(&mut self, column: String, suggestions: Vec<String>) {
        self.col_suggestions
            .insert(column.clone(), suggestions.clone());
        if let Some(modal) = &mut self.filter_modal {
            modal.set_suggestions(suggestions);
        }
    }

    pub fn open_saved_views_modal(&mut self, views: Vec<(usize, SavedView)>) {
        self.saved_views_modal = Some(SavedViewsModal::new(views));
    }

    pub fn set_status_message(&mut self, msg: String) {
        self.status_message = Some(msg);
    }

    // ── event handling ────────────────────────────────────────────────────────

    pub fn handle_event(&mut self, event: &Event) -> Option<Action> {
        if let Event::Key(_) = event {
            self.status_message = None;
        }

        if let Some(modal) = &mut self.edit_modal {
            match modal.handle_event(event) {
                EditModalResult::Active => return None,
                EditModalResult::Cancelled => {
                    self.edit_modal = None;
                    return None;
                }
                EditModalResult::Confirmed { col, new_value } => {
                    let pk_values = modal.pk_values().to_vec();
                    self.edit_modal = None;
                    return Some(Action::ExecuteUpdate {
                        schema: self.schema.clone(),
                        table: self.table.clone(),
                        pk_values,
                        col,
                        new_value,
                    });
                }
            }
        }

        if let Some(modal) = &mut self.saved_views_modal {
            match modal.handle_event(event) {
                SavedViewsResult::Active => return None,
                SavedViewsResult::Closed => {
                    self.saved_views_modal = None;
                    return None;
                }
                SavedViewsResult::Apply(filters) => {
                    self.saved_views_modal = None;
                    self.filters = filters.clone();
                    return Some(Action::RefreshTable {
                        schema: self.schema.clone(),
                        table: self.table.clone(),
                        filters,
                    });
                }
                SavedViewsResult::SaveAs(name) => {
                    self.saved_views_modal = None;
                    return Some(Action::SaveView {
                        name,
                        schema: self.schema.clone(),
                        table: self.table.clone(),
                        filters: self.filters.clone(),
                    });
                }
                SavedViewsResult::Delete(name) => {
                    return Some(Action::DeleteSavedView {
                        schema: self.schema.clone(),
                        table: self.table.clone(),
                        name,
                    });
                }
            }
        }

        if let Some(modal) = &mut self.filter_modal {
            match modal.handle_event(event) {
                FilterModalResult::Active => return None,
                FilterModalResult::Cancelled => {
                    self.filter_modal = None;
                    return None;
                }
                FilterModalResult::Confirmed(row) => {
                    self.filters.push(row);
                    self.filter_modal = None;
                    return Some(Action::RefreshTable {
                        schema: self.schema.clone(),
                        table: self.table.clone(),
                        filters: self.filters.clone(),
                    });
                }
                FilterModalResult::NeedSuggestions(col) => {
                    let mut suggestions = self.get_col_suggestions_from_rows(&col);
                    if let Some(cached) = self.col_suggestions.get(&col) {
                        for s in cached {
                            if !suggestions.contains(s) {
                                suggestions.push(s.clone());
                            }
                        }
                        suggestions.sort();
                    }
                    if let Some(modal) = &mut self.filter_modal {
                        modal.set_suggestions(suggestions);
                    }
                    return Some(Action::FetchFieldSuggestions {
                        schema: self.schema.clone(),
                        table: self.table.clone(),
                        column: col,
                    });
                }
            }
        }

        if let Event::Key(key) = event {
            match key.code {
                KeyCode::Char('j') | KeyCode::Down => self.select_next(),
                KeyCode::Char('k') | KeyCode::Up => self.select_prev(),
                KeyCode::Char('g') => self.select_first(),
                KeyCode::Char('G') => self.select_last(),
                KeyCode::Left => self.scroll_col_left(),
                KeyCode::Right => self.scroll_col_right(),
                KeyCode::Char('f') => return self.open_filter_modal(),
                KeyCode::Char('F') => return self.clear_filters(),
                KeyCode::Backspace => return self.remove_last_filter(),
                KeyCode::Char('v') => {
                    if !self.columns.is_empty() {
                        return Some(Action::OpenSavedViews);
                    }
                }
                KeyCode::Char('s') => {
                    if !self.filters.is_empty() {
                        self.saved_views_modal = Some(SavedViewsModal::new_save_mode(vec![]));
                    }
                }
                KeyCode::Char('p') => {
                    if !self.columns.is_empty() {
                        self.preview_open = !self.preview_open;
                        self.preview_scroll = 0;
                    }
                }
                KeyCode::Char('[') => {
                    if self.preview_open {
                        self.preview_scroll = self.preview_scroll.saturating_sub(1);
                    }
                }
                KeyCode::Char(']') => {
                    if self.preview_open {
                        self.preview_scroll += 1;
                    }
                }
                KeyCode::Char('e') => return self.open_edit_modal(),
                _ => {}
            }
        }
        None
    }

    fn get_col_suggestions_from_rows(&self, col: &str) -> Vec<String> {
        let Some(idx) = self.columns.iter().position(|c| c == col) else {
            return vec![];
        };
        let mut seen = std::collections::HashSet::new();
        let mut result = Vec::new();
        for row in &self.rows {
            if let Some(Some(val)) = row.get(idx) {
                if seen.insert(val.clone()) {
                    result.push(val.clone());
                }
            }
        }
        result.sort();
        result.truncate(50);
        result
    }

    fn open_filter_modal(&mut self) -> Option<Action> {
        if self.columns.is_empty() {
            return None;
        }
        let cols: Vec<(String, String)> = self
            .columns
            .iter()
            .zip(self.col_types.iter())
            .map(|(n, t)| (n.clone(), t.clone()))
            .collect();
        self.filter_modal = Some(FilterModal::new(cols, !self.filters.is_empty()));
        None
    }

    fn clear_filters(&mut self) -> Option<Action> {
        if self.filters.is_empty() {
            return None;
        }
        self.filters.clear();
        Some(Action::RefreshTable {
            schema: self.schema.clone(),
            table: self.table.clone(),
            filters: vec![],
        })
    }

    fn remove_last_filter(&mut self) -> Option<Action> {
        if self.filters.is_empty() {
            return None;
        }
        self.filters.pop();
        Some(Action::RefreshTable {
            schema: self.schema.clone(),
            table: self.table.clone(),
            filters: self.filters.clone(),
        })
    }

    fn open_edit_modal(&mut self) -> Option<Action> {
        if self.columns.is_empty() {
            return None;
        }
        if self.pk_cols.is_empty() {
            self.status_message = Some("Editing requires a primary key".to_string());
            return None;
        }
        let selected = self.table_state.selected()?;
        let row = self.rows.get(selected)?;
        let col_idx = self.col_offset.min(self.columns.len().saturating_sub(1));
        let col = self.columns[col_idx].clone();
        let current_value = row
            .get(col_idx)
            .and_then(|v| v.clone())
            .unwrap_or_else(|| "null".to_string());

        let pk_values: Vec<(String, String)> = self
            .pk_cols
            .iter()
            .filter_map(|pk| {
                let idx = self.columns.iter().position(|c| c == pk)?;
                let val = row
                    .get(idx)
                    .and_then(|v| v.clone())
                    .unwrap_or_else(|| "null".to_string());
                Some((pk.clone(), val))
            })
            .collect();

        self.edit_modal = Some(EditModal::new(
            self.schema.clone(),
            self.table.clone(),
            pk_values,
            col,
            current_value,
        ));
        None
    }

    fn select_next(&mut self) {
        let count = self.rows.len();
        if count == 0 {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => (i + 1).min(count - 1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.preview_scroll = 0;
    }

    fn select_prev(&mut self) {
        let count = self.rows.len();
        if count == 0 {
            return;
        }
        let i = match self.table_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.table_state.select(Some(i));
        self.preview_scroll = 0;
    }

    fn select_first(&mut self) {
        if !self.rows.is_empty() {
            self.table_state.select(Some(0));
            self.preview_scroll = 0;
        }
    }

    fn select_last(&mut self) {
        if !self.rows.is_empty() {
            self.table_state.select(Some(self.rows.len() - 1));
            self.preview_scroll = 0;
        }
    }

    fn scroll_col_left(&mut self) {
        self.col_offset = self.col_offset.saturating_sub(1);
        self.preview_scroll = 0;
    }

    fn scroll_col_right(&mut self) {
        if self.col_offset + 1 < self.columns.len() {
            self.col_offset += 1;
            self.preview_scroll = 0;
        }
    }

    // ── rendering ─────────────────────────────────────────────────────────────

    pub fn render(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        // Split into solid title bar + content (no border box)
        let [title_area, content_area] =
            Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);

        self.render_title_bar(frame, title_area, focused);

        // Empty / loading states
        if self.schema.is_empty() {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    "Select a table from the sidebar",
                    Style::default().fg(OVERLAY0),
                )))
                .alignment(Alignment::Center),
                content_area,
            );
            return;
        }

        if self.loading {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    "loading…",
                    Style::default().fg(OVERLAY0),
                )))
                .alignment(Alignment::Center),
                content_area,
            );
            return;
        }

        if self.columns.is_empty() {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    "No columns",
                    Style::default().fg(OVERLAY0),
                )))
                .alignment(Alignment::Center),
                content_area,
            );
            return;
        }

        if self.rows.is_empty() {
            let msg = if self.filters.is_empty() {
                "No rows"
            } else {
                "No rows match the active filters"
            };
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(msg, Style::default().fg(OVERLAY0))))
                    .alignment(Alignment::Center),
                content_area,
            );
            if let Some(modal) = &mut self.filter_modal {
                modal.render(frame, area);
            }
            if let Some(modal) = &mut self.saved_views_modal {
                modal.render(frame, area);
            }
            return;
        }

        // Split off optional preview at bottom
        let (body_area, preview_area) = if self.preview_open
            && self.table_state.selected().is_some()
        {
            let preview_h = ((content_area.height as usize * 35 / 100).max(5) as u16)
                .min(content_area.height.saturating_sub(5));
            let [ba, pa] = Layout::vertical([Constraint::Fill(1), Constraint::Length(preview_h)])
                .areas(content_area);
            (ba, Some(pa))
        } else {
            (content_area, None)
        };

        // Split off optional filter bar at top
        let (filter_area, table_area) = if !self.filters.is_empty() {
            let [fa, ta] = Layout::vertical([
                Constraint::Length(self.filters.len() as u16 + 1),
                Constraint::Fill(1),
            ])
            .areas(body_area);
            (Some(fa), ta)
        } else {
            (None, body_area)
        };

        if let Some(fa) = filter_area {
            self.render_filter_bar(frame, fa, focused);
        }

        self.render_table(frame, table_area, focused);

        if let Some(pa) = preview_area {
            self.render_preview(frame, pa, focused);
        }

        // Status message overlay
        if let Some(msg) = &self.status_message {
            let msg_area = Rect::new(
                content_area.x,
                content_area.y + content_area.height.saturating_sub(1),
                content_area.width,
                1,
            );
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    format!(" {} ", msg),
                    Style::default().fg(MANTLE).bg(YELLOW),
                ))),
                msg_area,
            );
        }

        // Modal overlays
        if let Some(modal) = &mut self.filter_modal {
            modal.render(frame, area);
        }
        if let Some(modal) = &mut self.saved_views_modal {
            modal.render(frame, area);
        }
        if let Some(modal) = &mut self.edit_modal {
            modal.render(frame, area);
        }
    }

    fn render_title_bar(&self, frame: &mut Frame, area: Rect, focused: bool) {
        let bar_bg = if focused { SURFACE0 } else { SURFACE1 };

        let line = if self.loading {
            Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    format!("{}.{}", self.schema, self.table),
                    Style::default()
                        .fg(BLUE)
                        .bg(bar_bg)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled("  loading…", Style::default().fg(OVERLAY0).bg(bar_bg)),
            ])
        } else if !self.columns.is_empty() {
            let selected = self.table_state.selected().map(|i| i + 1).unwrap_or(0);
            let mut spans = vec![
                Span::raw("  "),
                Span::styled(self.schema.clone(), Style::default().fg(SUBTEXT).bg(bar_bg)),
                Span::styled(".", Style::default().fg(OVERLAY0).bg(bar_bg)),
                Span::styled(
                    self.table.clone(),
                    Style::default()
                        .fg(BLUE)
                        .bg(bar_bg)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("  {}/{}", selected, self.rows.len()),
                    Style::default().fg(SUBTEXT).bg(bar_bg),
                ),
            ];
            if !self.pk_cols.is_empty() {
                spans.push(Span::styled("  ✎", Style::default().fg(PEACH).bg(bar_bg)));
            }
            if !self.filters.is_empty() {
                let n = self.filters.len();
                spans.push(Span::styled(
                    format!("  {} filter{}", n, if n == 1 { "" } else { "s" }),
                    Style::default().fg(YELLOW).bg(bar_bg),
                ));
            }
            if self.preview_open {
                spans.push(Span::styled(
                    "  preview",
                    Style::default().fg(TEAL).bg(bar_bg),
                ));
            }
            Line::from(spans)
        } else if !self.schema.is_empty() {
            Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    format!("{}.{}", self.schema, self.table),
                    Style::default().fg(BLUE).bg(bar_bg),
                ),
            ])
        } else {
            Line::from(vec![])
        };

        frame.render_widget(
            Paragraph::new(line).style(Style::default().bg(bar_bg)),
            area,
        );
    }

    fn render_table(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        // Clamp focused column to valid range.
        let col_focused = self.col_offset.min(self.columns.len().saturating_sub(1));

        // How many fixed-width columns fit (each column is COL_WIDTH + 1 gap, except last).
        // Account for 2-char left padding from Block::padding below.
        let available = area.width.saturating_sub(2);
        let visible_count = ((available + 1) / (COL_WIDTH + 1)).max(1) as usize;

        // Adjust viewport so the focused column is always visible.
        if col_focused < self.col_scroll {
            self.col_scroll = col_focused;
        } else if col_focused >= self.col_scroll + visible_count {
            self.col_scroll = col_focused + 1 - visible_count;
        }

        let col_start = self.col_scroll;
        let col_end = (col_start + visible_count).min(self.columns.len());
        let visible_range = col_start..col_end;
        // Index of the focused column within the visible slice.
        let focused_in_view = col_focused - col_start;

        let visible_cols = &self.columns[visible_range.clone()];

        let constraints: Vec<Constraint> = (0..visible_cols.len())
            .map(|_| Constraint::Length(COL_WIDTH))
            .collect();

        let header_bg = if focused { SURFACE0 } else { SURFACE1 };

        // Single-line header; focused column gets highlighted bg.
        let header_cells: Vec<Cell> = visible_cols
            .iter()
            .enumerate()
            .map(|(i, col)| {
                let is_focused = i == focused_in_view;
                let (name_fg, name_bg) = if is_focused {
                    if focused { (MANTLE, BLUE) } else { (OVERLAY0, SURFACE1) }
                } else {
                    if focused { (BLUE, SURFACE0) } else { (OVERLAY0, SURFACE1) }
                };
                Cell::from(Span::styled(
                    col.clone(),
                    Style::default().fg(name_fg).bg(name_bg).add_modifier(Modifier::BOLD),
                ))
                .style(Style::default().bg(header_bg))
            })
            .collect();

        let header = Row::new(header_cells)
            .height(1)
            .style(Style::default().bg(header_bg));

        let cell_text_fg = if focused { TEXT } else { SUBTEXT };
        let null_fg = if focused { OVERLAY0 } else { SURFACE1 };

        let data_rows: Vec<Row> = self
            .rows
            .iter()
            .map(|row| {
                let cells: Vec<Cell> = visible_range
                    .clone()
                    .map(|i| {
                        let val = row.get(i).and_then(|v| v.as_deref()).unwrap_or("null");
                        // Focused column gets a subtle background stripe.
                        let style = if i == col_focused && focused {
                            let fg = if val == "null" { null_fg } else { cell_text_fg };
                            Style::default().fg(fg).bg(SURFACE0)
                        } else {
                            let fg = if val == "null" { null_fg } else { cell_text_fg };
                            Style::default().fg(fg)
                        };
                        Cell::from(Span::styled(val.to_string(), style))
                    })
                    .collect();
                Row::new(cells)
            })
            .collect();

        // Selected row uses SURFACE1 so it contrasts with the SURFACE0 column stripe.
        let highlight_bg = SURFACE1;
        let highlight_fg = if focused { TEXT } else { SUBTEXT };

        let table = Table::new(data_rows, constraints)
            .header(header)
            .column_spacing(1)
            .row_highlight_style(
                Style::default()
                    .bg(highlight_bg)
                    .fg(highlight_fg)
                    .add_modifier(if focused {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            )
            .block(Block::default().padding(Padding::left(2)));

        frame.render_stateful_widget(table, area, &mut self.table_state);
    }

    fn render_preview(&self, frame: &mut Frame, area: Rect, focused: bool) {
        let col_idx = self.col_offset.min(self.columns.len().saturating_sub(1));
        let col_name = self.columns.get(col_idx).map(|s| s.as_str()).unwrap_or("");
        let col_type = self
            .col_types
            .get(col_idx)
            .map(|s| s.as_str())
            .unwrap_or("");

        let value = self
            .table_state
            .selected()
            .and_then(|i| self.rows.get(i))
            .and_then(|row| row.get(col_idx))
            .and_then(|v| v.as_deref())
            .unwrap_or("null");

        // Separator line + content
        let [sep_area, content_area] =
            Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);

        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    format!(" {} ", col_name),
                    Style::default()
                        .fg(MANTLE)
                        .bg(TEAL)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(" {} ", col_type),
                    Style::default().fg(SUBTEXT).bg(SURFACE1),
                ),
                Span::styled("  [/] scroll", Style::default().fg(OVERLAY0).bg(SURFACE1)),
            ]))
            .style(Style::default().bg(SURFACE1)),
            sep_area,
        );

        let scroll = self.preview_scroll as u16;

        let content_fg = if focused { TEXT } else { SUBTEXT };

        if let Ok(v) = serde_json::from_str::<serde_json::Value>(value) {
            let pretty = serde_json::to_string_pretty(&v).unwrap_or_else(|_| value.to_string());
            frame.render_widget(
                Paragraph::new(pretty)
                    .style(Style::default().fg(content_fg))
                    .scroll((scroll, 0)),
                content_area,
            );
        } else {
            frame.render_widget(
                Paragraph::new(value.to_string())
                    .style(Style::default().fg(content_fg))
                    .wrap(ratatui::widgets::Wrap { trim: false })
                    .scroll((scroll, 0)),
                content_area,
            );
        }
    }

    fn render_filter_bar(&self, frame: &mut Frame, area: Rect, focused: bool) {
        let filter_fg = if focused { YELLOW } else { OVERLAY0 };
        let conn_fg = if focused { BLUE } else { OVERLAY0 };

        let mut lines: Vec<Line> = self
            .filters
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let label = f.display_label();
                if i + 1 < self.filters.len() {
                    let conn_label = match f.connector {
                        Connector::And => " AND",
                        Connector::Or => " OR",
                    };
                    Line::from(vec![
                        Span::raw("  "),
                        Span::styled(label, Style::default().fg(filter_fg)),
                        Span::styled(conn_label, Style::default().fg(conn_fg)),
                    ])
                } else {
                    Line::from(vec![
                        Span::raw("  "),
                        Span::styled(label, Style::default().fg(filter_fg)),
                    ])
                }
            })
            .collect();

        // Separator
        lines.push(Line::from(Span::styled(
            "─".repeat(area.width as usize),
            Style::default().fg(SURFACE1),
        )));

        frame.render_widget(Paragraph::new(lines), area);
    }
}
