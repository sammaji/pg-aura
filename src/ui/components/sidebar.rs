use crossterm::event::KeyCode;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, List, ListItem, ListState, Paragraph},
};

use crate::{action::Action, event::Event, theme::*};

pub struct Sidebar {
    schemas: Vec<SchemaNode>,
    list_state: ListState,
    pub loading: bool,
}

struct SchemaNode {
    name: String,
    expanded: bool,
    tables_expanded: bool,
    views_expanded: bool,
    tables: Vec<String>,
    views: Vec<String>,
    loaded: bool,
    loading: bool,
}

impl SchemaNode {
    fn new(name: String) -> Self {
        Self {
            name,
            expanded: false,
            tables_expanded: true,
            views_expanded: true,
            tables: vec![],
            views: vec![],
            loaded: false,
            loading: false,
        }
    }
}

/// Represents a single visible row in the flattened tree.
#[derive(Clone, PartialEq)]
enum TreeItem {
    Schema(usize),
    TablesHeader(usize),
    Table { si: usize, ti: usize },
    ViewsHeader(usize),
    View { si: usize, vi: usize },
    Loading(usize),
}

impl Sidebar {
    pub fn new() -> Self {
        Self {
            schemas: vec![],
            list_state: ListState::default(),
            loading: true,
        }
    }

    pub fn set_schemas(&mut self, schemas: Vec<String>) {
        self.loading = false;
        self.schemas = schemas.into_iter().map(SchemaNode::new).collect();
        if !self.schemas.is_empty() {
            self.list_state.select(Some(0));
        }
    }

    pub fn set_schema_objects(
        &mut self,
        schema_name: &str,
        tables: Vec<String>,
        views: Vec<String>,
    ) {
        if let Some(s) = self.schemas.iter_mut().find(|s| s.name == schema_name) {
            s.tables = tables;
            s.views = views;
            s.loaded = true;
            s.loading = false;
        }
    }

    // ── event handling ────────────────────────────────────────────────────────

    pub fn handle_event(&mut self, event: &Event) -> Option<Action> {
        if let Event::Key(key) = event {
            match key.code {
                KeyCode::Char('j') | KeyCode::Down => {
                    self.select_next();
                    None
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.select_prev();
                    None
                }
                KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Char('l') | KeyCode::Right => {
                    self.activate_selected()
                }
                KeyCode::Char('h') | KeyCode::Left => {
                    self.collapse_or_parent();
                    None
                }
                _ => None,
            }
        } else {
            None
        }
    }

    fn activate_selected(&mut self) -> Option<Action> {
        let items = self.visible_items();
        let idx = self.list_state.selected()?;
        if idx >= items.len() {
            return None;
        }
        match items[idx].clone() {
            TreeItem::Schema(si) => {
                let schema = &mut self.schemas[si];
                if schema.expanded {
                    schema.expanded = false;
                } else {
                    schema.expanded = true;
                    if !schema.loaded && !schema.loading {
                        schema.loading = true;
                        return Some(Action::ExpandSchema(schema.name.clone()));
                    }
                }
                None
            }
            TreeItem::TablesHeader(si) => {
                self.schemas[si].tables_expanded = !self.schemas[si].tables_expanded;
                None
            }
            TreeItem::ViewsHeader(si) => {
                self.schemas[si].views_expanded = !self.schemas[si].views_expanded;
                None
            }
            TreeItem::Table { si, ti } => {
                let schema = self.schemas[si].name.clone();
                let table = self.schemas[si].tables[ti].clone();
                Some(Action::SelectTable { schema, table })
            }
            TreeItem::View { si, vi } => {
                let schema = self.schemas[si].name.clone();
                let table = self.schemas[si].views[vi].clone();
                Some(Action::SelectTable { schema, table })
            }
            TreeItem::Loading(_) => None,
        }
    }

    /// `h` / Left arrow: collapse the current item or jump to its parent schema.
    fn collapse_or_parent(&mut self) {
        let items = self.visible_items();
        let idx = match self.list_state.selected() {
            Some(i) if i < items.len() => i,
            _ => return,
        };

        let (collapse_si, navigate_si) = match &items[idx] {
            TreeItem::Schema(si) if self.schemas[*si].expanded => (Some(*si), None),
            TreeItem::TablesHeader(si)
            | TreeItem::Table { si, .. }
            | TreeItem::ViewsHeader(si)
            | TreeItem::View { si, .. }
            | TreeItem::Loading(si) => (None, Some(*si)),
            _ => (None, None),
        };

        if let Some(si) = collapse_si {
            self.schemas[si].expanded = false;
        }
        if let Some(si) = navigate_si {
            if let Some(pos) = items.iter().position(|i| *i == TreeItem::Schema(si)) {
                self.list_state.select(Some(pos));
            }
        }
    }

    fn select_next(&mut self) {
        let count = self.visible_items().len();
        if count == 0 {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => (i + 1).min(count - 1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn select_prev(&mut self) {
        let count = self.visible_items().len();
        if count == 0 {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    // ── tree structure ────────────────────────────────────────────────────────

    fn visible_items(&self) -> Vec<TreeItem> {
        let mut items = Vec::new();
        for (si, schema) in self.schemas.iter().enumerate() {
            items.push(TreeItem::Schema(si));
            if schema.expanded {
                if schema.loading {
                    items.push(TreeItem::Loading(si));
                } else if schema.loaded {
                    if !schema.tables.is_empty() {
                        items.push(TreeItem::TablesHeader(si));
                        if schema.tables_expanded {
                            for ti in 0..schema.tables.len() {
                                items.push(TreeItem::Table { si, ti });
                            }
                        }
                    }
                    if !schema.views.is_empty() {
                        items.push(TreeItem::ViewsHeader(si));
                        if schema.views_expanded {
                            for vi in 0..schema.views.len() {
                                items.push(TreeItem::View { si, vi });
                            }
                        }
                    }
                }
            }
        }
        items
    }

    // ── rendering ─────────────────────────────────────────────────────────────

    pub fn render(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        // Fill sidebar with Mantle background — no border
        frame.render_widget(Block::default().style(Style::default().bg(MANTLE)), area);

        if self.loading {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    "  loading…",
                    Style::default().fg(OVERLAY0).bg(MANTLE),
                ))),
                area,
            );
            return;
        }

        let items = self.build_list_items(focused);
        let highlight = if focused {
            Style::default()
                .bg(SURFACE0)
                .fg(TEXT)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().bg(SURFACE0).fg(OVERLAY0)
        };
        let list = List::new(items)
            .style(Style::default().bg(MANTLE))
            .highlight_style(highlight);

        frame.render_stateful_widget(list, area, &mut self.list_state);
    }

    fn build_list_items(&self, focused: bool) -> Vec<ListItem<'static>> {
        // When sidebar is not focused, dim all text toward OVERLAY0
        let (schema_fg, table_fg, section_fg, icon_fg, views_fg) = if focused {
            (TEXT, TEXT, SUBTEXT, MAUVE, TEAL)
        } else {
            (SUBTEXT, OVERLAY0, OVERLAY0, OVERLAY0, OVERLAY0)
        };

        self.visible_items()
            .into_iter()
            .map(|item| match item {
                TreeItem::Schema(si) => {
                    let s = &self.schemas[si];
                    let arrow = if s.expanded { "⌄ " } else { "› " };
                    ListItem::new(Line::from(vec![
                        Span::styled(arrow, Style::default().fg(icon_fg)),
                        Span::styled(
                            s.name.clone(),
                            Style::default().fg(schema_fg).add_modifier(if focused {
                                Modifier::BOLD
                            } else {
                                Modifier::empty()
                            }),
                        ),
                    ]))
                }
                TreeItem::TablesHeader(si) => {
                    let s = &self.schemas[si];
                    let arrow = if s.tables_expanded { "⌄ " } else { "› " };
                    ListItem::new(Line::from(vec![
                        Span::raw("  "),
                        Span::styled(arrow, Style::default().fg(section_fg)),
                        Span::styled("tables ", Style::default().fg(section_fg)),
                        Span::styled(
                            format!("{}", s.tables.len()),
                            Style::default().fg(section_fg),
                        ),
                    ]))
                }
                TreeItem::Table { si, ti } => {
                    let schema = &self.schemas[si];
                    let connector = if ti == schema.tables.len() - 1 { "└─ " } else { "├─ " };
                    let name = schema.tables[ti].clone();
                    ListItem::new(Line::from(vec![
                        Span::raw("    "),
                        Span::styled(
                            connector,
                            Style::default().fg(if focused { BLUE } else { OVERLAY0 }),
                        ),
                        Span::styled(name, Style::default().fg(table_fg)),
                    ]))
                }
                TreeItem::ViewsHeader(si) => {
                    let s = &self.schemas[si];
                    let arrow = if s.views_expanded { "⌄ " } else { "› " };
                    ListItem::new(Line::from(vec![
                        Span::raw("  "),
                        Span::styled(arrow, Style::default().fg(section_fg)),
                        Span::styled("views ", Style::default().fg(views_fg)),
                        Span::styled(
                            format!("{}", s.views.len()),
                            Style::default().fg(section_fg),
                        ),
                    ]))
                }
                TreeItem::View { si, vi } => {
                    let schema = &self.schemas[si];
                    let connector = if vi == schema.views.len() - 1 { "└─ " } else { "├─ " };
                    let name = schema.views[vi].clone();
                    ListItem::new(Line::from(vec![
                        Span::raw("    "),
                        Span::styled(connector, Style::default().fg(views_fg)),
                        Span::styled(name, Style::default().fg(views_fg)),
                    ]))
                }
                TreeItem::Loading(_) => ListItem::new(Line::from(Span::styled(
                    "    loading…",
                    Style::default().fg(OVERLAY0),
                ))),
            })
            .collect()
    }
}
