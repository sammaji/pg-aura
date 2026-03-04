use crate::{config::ConnectionConfig, filter::FilterRow};

#[derive(Debug, Clone)]
pub enum Action {
    Quit,
    AttemptConnect(ConnectionConfig),
    SaveConnections(Vec<ConnectionConfig>),
    ExpandSchema(String),
    SelectTable { schema: String, table: String },
    RefreshTable {
        schema: String,
        table: String,
        filters: Vec<FilterRow>,
    },
    // Filter intellisense
    FetchFieldSuggestions {
        schema: String,
        table: String,
        column: String,
    },
    // Saved views
    OpenSavedViews,
    SaveView {
        name: String,
        schema: String,
        table: String,
        filters: Vec<FilterRow>,
    },
    DeleteSavedView {
        schema: String,
        table: String,
        name: String,
    },
    // Edit
    ExecuteUpdate {
        schema: String,
        table: String,
        pk_values: Vec<(String, String)>,
        col: String,
        new_value: String,
    },
}
