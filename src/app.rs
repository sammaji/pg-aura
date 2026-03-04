use anyhow::Result;
use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture, KeyCode, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal,
    layout::{Constraint, Layout},
};
use sqlx::PgPool;
use std::io;
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    action::Action,
    config::{Config, ConnectionConfig},
    event::{Event, EventHandler},
    saved_views::{SavedView, SavedViews},
    ui::components::{
        connection_picker::ConnectionPicker,
        sidebar::Sidebar,
        statusbar::StatusBar,
        table_view::TableView,
        topbar::TopBar,
    },
};

#[derive(PartialEq)]
enum Screen {
    ConnectionPicker,
    Explorer,
}

#[derive(PartialEq)]
enum ExplorerPanel {
    Sidebar,
    Main,
}

pub struct App {
    running: bool,
    screen: Screen,
    config: Config,
    // Connection picker screen
    connection_picker: ConnectionPicker,
    pending_config: Option<ConnectionConfig>,
    // Explorer screen
    sidebar: Sidebar,
    table_view: TableView,
    active_panel: ExplorerPanel,
    connected_config: Option<ConnectionConfig>,
    db_pool: Option<PgPool>,
    // Saved views & current table tracking
    saved_views: SavedViews,
    current_schema: Option<String>,
    current_table: Option<String>,
}

impl App {
    pub fn new(config: Config) -> Self {
        let connections = config.connections.clone();
        Self {
            running: true,
            screen: Screen::ConnectionPicker,
            connection_picker: ConnectionPicker::new(connections),
            pending_config: None,
            sidebar: Sidebar::new(),
            table_view: TableView::new(),
            active_panel: ExplorerPanel::Sidebar,
            connected_config: None,
            db_pool: None,
            saved_views: SavedViews::load(),
            current_schema: None,
            current_table: None,
            config,
        }
    }

    pub async fn run(&mut self) -> Result<()> {
        let mut terminal = setup_terminal()?;
        let mut events = EventHandler::new(250);
        let event_tx = events.sender();

        while self.running {
            terminal.draw(|f| self.render(f))?;

            if let Some(event) = events.next().await {
                if let Some(action) = self.handle_event(event, &event_tx) {
                    self.apply(action, &event_tx).await;
                }
            }
        }

        restore_terminal(&mut terminal)?;
        Ok(())
    }

    /// Reads an event and returns an action to be applied.
    fn handle_event(&mut self, event: Event, event_tx: &UnboundedSender<Event>) -> Option<Action> {
        if let Event::Key(k) = &event {
            if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                return Some(Action::Quit);
            }
        }

        // Async results from background tasks are handled at the app level.
        match &event {
            Event::DbConnected(_)
            | Event::DbError(_)
            | Event::SchemasLoaded(_)
            | Event::SchemaObjectsLoaded { .. }
            | Event::TableDataLoaded(_)
            | Event::FieldSuggestionsLoaded { .. }
            | Event::UpdateExecuted => {
                return self.handle_db_event(event, event_tx);
            }
            _ => {}
        }

        match self.screen {
            Screen::ConnectionPicker => self.connection_picker.handle_event(&event),
            Screen::Explorer => self.handle_explorer_event(event),
        }
    }

    fn handle_db_event(
        &mut self,
        event: Event,
        event_tx: &UnboundedSender<Event>,
    ) -> Option<Action> {
        match event {
            Event::DbConnected(pool) => {
                let tx = event_tx.clone();
                let pool_task = pool.clone();
                tokio::spawn(async move {
                    match crate::db::introspect::list_schemas(&pool_task).await {
                        Ok(s) => {
                            let _ = tx.send(Event::SchemasLoaded(s));
                        }
                        Err(e) => {
                            let _ = tx.send(Event::DbError(e.to_string()));
                        }
                    }
                });

                self.db_pool = Some(pool);
                self.connected_config = self.pending_config.take();
                self.sidebar = Sidebar::new();
                self.table_view = TableView::new();
                self.active_panel = ExplorerPanel::Sidebar;
                self.current_schema = None;
                self.current_table = None;
                self.screen = Screen::Explorer;
                None
            }
            Event::DbError(msg) => {
                if self.screen == Screen::ConnectionPicker {
                    self.connection_picker.set_connecting(false);
                    self.connection_picker
                        .set_status(Some(format!("Connection failed: {msg}")));
                } else {
                    self.table_view.set_status_message(msg);
                }
                None
            }
            Event::SchemasLoaded(schemas) => {
                self.sidebar.set_schemas(schemas);
                None
            }
            Event::SchemaObjectsLoaded {
                schema,
                tables,
                views,
            } => {
                self.sidebar.set_schema_objects(&schema, tables, views);
                None
            }
            Event::TableDataLoaded(data) => {
                self.table_view.set_data(data);
                None
            }
            Event::FieldSuggestionsLoaded {
                column,
                suggestions,
            } => {
                self.table_view.set_column_suggestions(column, suggestions);
                None
            }
            Event::UpdateExecuted => {
                if let (Some(schema), Some(table)) =
                    (self.current_schema.clone(), self.current_table.clone())
                {
                    let filters = self.table_view.filters().to_vec();
                    self.table_view.start_refresh(filters.clone());
                    if let Some(pool) = self.db_pool.clone() {
                        let tx = event_tx.clone();
                        tokio::spawn(async move {
                            match crate::db::introspect::fetch_table_page(
                                &pool, &schema, &table, &filters, 0, 500,
                            )
                            .await
                            {
                                Ok(data) => {
                                    let _ = tx.send(Event::TableDataLoaded(data));
                                }
                                Err(e) => {
                                    let _ = tx.send(Event::DbError(e.to_string()));
                                }
                            }
                        });
                    }
                }
                None
            }
            _ => unreachable!(),
        }
    }

    fn handle_explorer_event(&mut self, event: Event) -> Option<Action> {
        if let Event::Key(k) = &event {
            match k.code {
                KeyCode::Tab => {
                    self.active_panel = match self.active_panel {
                        ExplorerPanel::Sidebar => ExplorerPanel::Main,
                        ExplorerPanel::Main => ExplorerPanel::Sidebar,
                    };
                    return None;
                }
                KeyCode::Char('q') => return Some(Action::Quit),
                _ => {}
            }
        }

        match self.active_panel {
            ExplorerPanel::Sidebar => self.sidebar.handle_event(&event),
            ExplorerPanel::Main => self.table_view.handle_event(&event),
        }
    }

    // ── action application ────────────────────────────────────────────────────

    async fn apply(&mut self, action: Action, event_tx: &UnboundedSender<Event>) {
        match action {
            Action::Quit => self.running = false,

            Action::AttemptConnect(cfg) => {
                self.pending_config = Some(cfg.clone());
                self.connection_picker.set_connecting(true);
                self.connection_picker
                    .set_status(Some("Connecting…".into()));

                let tx = event_tx.clone();
                tokio::spawn(async move {
                    match crate::db::connection::connect(&cfg).await {
                        Ok(pool) => {
                            let _ = tx.send(Event::DbConnected(pool));
                        }
                        Err(e) => {
                            let _ = tx.send(Event::DbError(e.to_string()));
                        }
                    }
                });
            }

            Action::SaveConnections(connections) => {
                self.config.connections = connections;
                if let Err(e) = self.config.save() {
                    self.connection_picker
                        .set_status(Some(format!("Failed to save config: {e}")));
                }
            }

            Action::ExpandSchema(schema_name) => {
                if let Some(pool) = self.db_pool.clone() {
                    let tx = event_tx.clone();
                    tokio::spawn(async move {
                        match crate::db::introspect::list_schema_objects(&pool, &schema_name).await
                        {
                            Ok((tables, views)) => {
                                let _ = tx.send(Event::SchemaObjectsLoaded {
                                    schema: schema_name,
                                    tables,
                                    views,
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(Event::DbError(e.to_string()));
                            }
                        }
                    });
                }
            }

            Action::SelectTable { schema, table } => {
                self.current_schema = Some(schema.clone());
                self.current_table = Some(table.clone());
                self.table_view.start_loading(schema.clone(), table.clone());
                if let Some(pool) = self.db_pool.clone() {
                    let tx = event_tx.clone();
                    tokio::spawn(async move {
                        match crate::db::introspect::fetch_table_page(
                            &pool,
                            &schema,
                            &table,
                            &[],
                            0,
                            500,
                        )
                        .await
                        {
                            Ok(data) => {
                                let _ = tx.send(Event::TableDataLoaded(data));
                            }
                            Err(e) => {
                                let _ = tx.send(Event::DbError(e.to_string()));
                            }
                        }
                    });
                }
            }

            Action::RefreshTable {
                schema,
                table,
                filters,
            } => {
                self.current_schema = Some(schema.clone());
                self.current_table = Some(table.clone());
                self.table_view.start_refresh(filters.clone());
                if let Some(pool) = self.db_pool.clone() {
                    let tx = event_tx.clone();
                    tokio::spawn(async move {
                        match crate::db::introspect::fetch_table_page(
                            &pool, &schema, &table, &filters, 0, 500,
                        )
                        .await
                        {
                            Ok(data) => {
                                let _ = tx.send(Event::TableDataLoaded(data));
                            }
                            Err(e) => {
                                let _ = tx.send(Event::DbError(e.to_string()));
                            }
                        }
                    });
                }
            }

            Action::FetchFieldSuggestions {
                schema,
                table,
                column,
            } => {
                if let Some(pool) = self.db_pool.clone() {
                    let tx = event_tx.clone();
                    tokio::spawn(async move {
                        let suggestions = crate::db::introspect::fetch_column_distinct(
                            &pool, &schema, &table, &column,
                        )
                        .await;
                        let _ = tx.send(Event::FieldSuggestionsLoaded {
                            column,
                            suggestions,
                        });
                    });
                }
            }

            Action::OpenSavedViews => {
                if let (Some(schema), Some(table)) =
                    (self.current_schema.as_ref(), self.current_table.as_ref())
                {
                    let views: Vec<(usize, SavedView)> = self
                        .saved_views
                        .views_for(schema, table)
                        .into_iter()
                        .map(|(i, v)| (i, v.clone()))
                        .collect();
                    self.table_view.open_saved_views_modal(views);
                }
            }

            Action::SaveView {
                name,
                schema,
                table,
                filters,
            } => {
                self.saved_views.views.push(SavedView {
                    name,
                    schema,
                    table,
                    filters,
                });
                let _ = self.saved_views.save();
            }

            Action::DeleteSavedView {
                schema,
                table,
                name,
            } => {
                self.saved_views
                    .views
                    .retain(|v| !(v.schema == schema && v.table == table && v.name == name));
                let _ = self.saved_views.save();
            }

            Action::ExecuteUpdate {
                schema,
                table,
                pk_values,
                col,
                new_value,
            } => {
                if let Some(pool) = self.db_pool.clone() {
                    let tx = event_tx.clone();
                    tokio::spawn(async move {
                        match crate::db::introspect::execute_update(
                            &pool, &schema, &table, &pk_values, &col, &new_value,
                        )
                        .await
                        {
                            Ok(()) => {
                                let _ = tx.send(Event::UpdateExecuted);
                            }
                            Err(e) => {
                                let _ = tx.send(Event::DbError(e.to_string()));
                            }
                        }
                    });
                }
            }
        }
    }

    // ── rendering ─────────────────────────────────────────────────────────────

    fn render(&mut self, frame: &mut Frame) {
        match self.screen {
            Screen::ConnectionPicker => {
                self.connection_picker.render(frame, frame.area());
            }
            Screen::Explorer => {
                self.render_explorer(frame);
            }
        }
    }

    fn render_explorer(&mut self, frame: &mut Frame) {
        let area = frame.area();

        let [header, body, help] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(area);

        // 31-col sidebar flush against main panel
        let [sidebar_area, main_area] = Layout::horizontal([
            Constraint::Length(31),
            Constraint::Fill(1),
        ])
        .areas(body);

        let conn = self.connected_config.as_ref().map_or_else(
            || "connected".to_string(),
            |c| format!("{}@{}:{}/{}", c.username, c.host, c.port, c.database),
        );
        let panel_label = match self.active_panel {
            ExplorerPanel::Sidebar => " explorer ",
            ExplorerPanel::Main => " table ",
        };
        TopBar { conn: &conn, panel_label }.render(frame, header);

        self.sidebar.render(
            frame,
            sidebar_area,
            self.active_panel == ExplorerPanel::Sidebar,
        );
        self.table_view
            .render(frame, main_area, self.active_panel == ExplorerPanel::Main);

        let (status_label, hints): (&str, &[(&str, &str)]) = match self.active_panel {
            ExplorerPanel::Sidebar => (
                " SIDEBAR ",
                &[
                    ("j/k", "navigate"),
                    ("enter", "select"),
                    ("h", "collapse"),
                    ("tab", "switch"),
                    ("q", "quit"),
                ],
            ),
            ExplorerPanel::Main => (
                " MAIN ",
                &[
                    ("j/k", "rows"),
                    ("←/→", "cols"),
                    ("f", "filter"),
                    ("⌫", "rm filter"),
                    ("F", "clear"),
                    ("v", "views"),
                    ("s", "save"),
                    ("p", "preview"),
                    ("e", "edit"),
                    ("tab", "switch"),
                    ("q", "quit"),
                ],
            ),
        };
        StatusBar { panel_label: status_label, hints }.render(frame, help);
    }

}

fn setup_terminal() -> Result<Terminal<ratatui::backend::CrosstermBackend<io::Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = ratatui::backend::CrosstermBackend::new(stdout);
    Ok(Terminal::new(backend)?)
}

fn restore_terminal(
    terminal: &mut Terminal<ratatui::backend::CrosstermBackend<io::Stdout>>,
) -> Result<()> {
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture,
    )?;
    terminal.show_cursor()?;
    Ok(())
}
