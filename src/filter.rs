use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FilterOperator {
    Eq,
    Ne,
    Gt,
    Lt,
    Gte,
    Lte,
    Contains,
    StartsWith,
    EndsWith,
    IsNull,
    IsNotNull,
}

impl FilterOperator {
    pub fn label(&self) -> &str {
        match self {
            Self::Eq => "=",
            Self::Ne => "≠",
            Self::Gt => ">",
            Self::Lt => "<",
            Self::Gte => "≥",
            Self::Lte => "≤",
            Self::Contains => "contains",
            Self::StartsWith => "starts with",
            Self::EndsWith => "ends with",
            Self::IsNull => "is null",
            Self::IsNotNull => "is not null",
        }
    }

    pub fn all() -> Vec<FilterOperator> {
        vec![
            Self::Eq,
            Self::Ne,
            Self::Gt,
            Self::Lt,
            Self::Gte,
            Self::Lte,
            Self::Contains,
            Self::StartsWith,
            Self::EndsWith,
            Self::IsNull,
            Self::IsNotNull,
        ]
    }

    pub fn needs_value(&self) -> bool {
        !matches!(self, Self::IsNull | Self::IsNotNull)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Connector {
    And,
    Or,
}

impl Connector {
    pub fn label(&self) -> &str {
        match self {
            Self::And => "AND",
            Self::Or => "OR",
        }
    }

    pub fn toggle(&self) -> Self {
        match self {
            Self::And => Self::Or,
            Self::Or => Self::And,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterRow {
    pub field: String,
    pub operator: FilterOperator,
    pub value: String,
    /// Connector to the *next* filter; ignored on the last row.
    pub connector: Connector,
}

impl FilterRow {
    pub fn display_label(&self) -> String {
        if self.operator.needs_value() {
            format!("{} {} \"{}\"", self.field, self.operator.label(), self.value)
        } else {
            format!("{} {}", self.field, self.operator.label())
        }
    }
}

/// Build a parameterized WHERE clause.
/// Parameters are numbered from $1 upward — callers bind these values first,
/// then bind LIMIT and OFFSET after them.
/// Returns `("WHERE ...", vec_of_bind_values)` or `("", vec![])` if no filters.
pub fn build_where_clause(filters: &[FilterRow]) -> (String, Vec<String>) {
    if filters.is_empty() {
        return (String::new(), vec![]);
    }

    let mut parts: Vec<String> = Vec::new();
    let mut params: Vec<String> = Vec::new();
    let mut idx: usize = 1;

    for (i, filter) in filters.iter().enumerate() {
        let col = quote_col(&filter.field);

        let clause = match &filter.operator {
            FilterOperator::Eq => {
                let s = format!("{} = ${}", col, idx);
                params.push(filter.value.clone());
                idx += 1;
                s
            }
            FilterOperator::Ne => {
                let s = format!("{} != ${}", col, idx);
                params.push(filter.value.clone());
                idx += 1;
                s
            }
            FilterOperator::Gt => {
                let s = format!("{} > ${}", col, idx);
                params.push(filter.value.clone());
                idx += 1;
                s
            }
            FilterOperator::Lt => {
                let s = format!("{} < ${}", col, idx);
                params.push(filter.value.clone());
                idx += 1;
                s
            }
            FilterOperator::Gte => {
                let s = format!("{} >= ${}", col, idx);
                params.push(filter.value.clone());
                idx += 1;
                s
            }
            FilterOperator::Lte => {
                let s = format!("{} <= ${}", col, idx);
                params.push(filter.value.clone());
                idx += 1;
                s
            }
            FilterOperator::Contains => {
                let s = format!("{}::text ILIKE ${}", col, idx);
                params.push(format!("%{}%", filter.value));
                idx += 1;
                s
            }
            FilterOperator::StartsWith => {
                let s = format!("{}::text ILIKE ${}", col, idx);
                params.push(format!("{}%", filter.value));
                idx += 1;
                s
            }
            FilterOperator::EndsWith => {
                let s = format!("{}::text ILIKE ${}", col, idx);
                params.push(format!("%{}", filter.value));
                idx += 1;
                s
            }
            FilterOperator::IsNull => format!("{} IS NULL", col),
            FilterOperator::IsNotNull => format!("{} IS NOT NULL", col),
        };

        if i == 0 {
            parts.push(clause);
        } else {
            // The connector from the *previous* row joins it to this clause.
            let conn = filters[i - 1].connector.label();
            parts.push(format!("{} {}", conn, clause));
        }
    }

    (format!("WHERE {}", parts.join(" ")), params)
}

fn quote_col(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}
