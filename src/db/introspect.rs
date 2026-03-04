use anyhow::Result;
use sqlx::{postgres::PgArguments, Arguments, PgPool, Row};

use crate::filter::{build_where_clause, FilterRow};

pub async fn list_schemas(pool: &PgPool) -> Result<Vec<String>> {
    let schemas = sqlx::query_scalar::<_, String>(
        r#"
        SELECT schema_name
        FROM information_schema.schemata
        WHERE schema_name NOT IN ('pg_catalog', 'information_schema', 'pg_toast')
          AND schema_name NOT LIKE 'pg_temp_%'
          AND schema_name NOT LIKE 'pg_toast_temp_%'
        ORDER BY
            CASE WHEN schema_name = 'public' THEN 0 ELSE 1 END,
            schema_name
        "#,
    )
    .fetch_all(pool)
    .await?;
    Ok(schemas)
}

#[derive(sqlx::FromRow)]
struct TableRow {
    table_name: String,
    table_type: String,
}

// ── table data ────────────────────────────────────────────────────────────────

#[derive(Debug)]
pub struct TableData {
    pub columns: Vec<String>,
    pub col_types: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub pk_cols: Vec<String>,
}

#[derive(sqlx::FromRow)]
struct ColumnRow {
    column_name: String,
    data_type: String,
}

/// Fetches a page of rows from a table, casting all values to TEXT.
/// `filters` are translated to a parameterized WHERE clause.
pub async fn fetch_table_page(
    pool: &PgPool,
    schema: &str,
    table: &str,
    filters: &[FilterRow],
    offset: i64,
    limit: i64,
) -> Result<TableData> {
    let col_rows = sqlx::query_as::<_, ColumnRow>(
        "SELECT column_name, data_type \
         FROM information_schema.columns \
         WHERE table_schema = $1 AND table_name = $2 \
         ORDER BY ordinal_position",
    )
    .bind(schema)
    .bind(table)
    .fetch_all(pool)
    .await?;

    if col_rows.is_empty() {
        return Ok(TableData {
            columns: vec![],
            col_types: vec![],
            rows: vec![],
            pk_cols: vec![],
        });
    }

    let columns: Vec<String> = col_rows.iter().map(|r| r.column_name.clone()).collect();
    let col_types: Vec<String> = col_rows.iter().map(|r| r.data_type.clone()).collect();

    // Cast every column to TEXT server-side so we can always use try_get::<Option<String>>
    let col_sql = columns
        .iter()
        .map(|name| format!("CAST({} AS TEXT)", quote_ident(name)))
        .collect::<Vec<_>>()
        .join(", ");

    // Build WHERE clause; filter params are $1..$n, then LIMIT is $(n+1), OFFSET is $(n+2)
    let (where_sql, filter_params) = build_where_clause(filters);
    let limit_idx = filter_params.len() + 1;
    let offset_idx = filter_params.len() + 2;

    let sql = format!(
        "SELECT {} FROM {}.{} {} LIMIT ${} OFFSET ${}",
        col_sql,
        quote_ident(schema),
        quote_ident(table),
        where_sql,
        limit_idx,
        offset_idx,
    );

    // Build arguments dynamically: filter values first, then limit/offset
    let mut args = PgArguments::default();
    for param in &filter_params {
        args.add(param.as_str())
            .map_err(|e| anyhow::anyhow!("{}", e))?;
    }
    args.add(limit).map_err(|e| anyhow::anyhow!("{}", e))?;
    args.add(offset).map_err(|e| anyhow::anyhow!("{}", e))?;

    let raw_rows = sqlx::query_with(&sql, args).fetch_all(pool).await?;

    let rows = raw_rows
        .iter()
        .map(|row| {
            (0..columns.len())
                .map(|i| row.try_get::<Option<String>, _>(i).unwrap_or(None))
                .collect()
        })
        .collect();

    let pk_cols = sqlx::query_scalar::<_, String>(
        "SELECT kcu.column_name \
         FROM information_schema.table_constraints tc \
         JOIN information_schema.key_column_usage kcu \
           ON tc.constraint_name = kcu.constraint_name \
           AND tc.table_schema = kcu.table_schema \
         WHERE tc.constraint_type = 'PRIMARY KEY' \
           AND tc.table_schema = $1 \
           AND tc.table_name = $2 \
         ORDER BY kcu.ordinal_position",
    )
    .bind(schema)
    .bind(table)
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    Ok(TableData {
        columns,
        col_types,
        rows,
        pk_cols,
    })
}

/// Fetch up to 50 distinct non-null text values for a column (for intellisense).
pub async fn fetch_column_distinct(
    pool: &PgPool,
    schema: &str,
    table: &str,
    col: &str,
) -> Vec<String> {
    let sql = format!(
        "SELECT DISTINCT {}::text FROM {}.{} WHERE {} IS NOT NULL ORDER BY 1 LIMIT 50",
        quote_ident(col),
        quote_ident(schema),
        quote_ident(table),
        quote_ident(col),
    );
    sqlx::query_scalar::<_, String>(&sql)
        .fetch_all(pool)
        .await
        .unwrap_or_default()
}

/// Execute an UPDATE statement given PK values, column name, and new value.
pub async fn execute_update(
    pool: &PgPool,
    schema: &str,
    table: &str,
    pk_values: &[(String, String)],
    col: &str,
    new_value: &str,
) -> Result<()> {
    if pk_values.is_empty() {
        return Err(anyhow::anyhow!("No primary key values provided"));
    }

    let mut args = PgArguments::default();
    args.add(new_value).map_err(|e| anyhow::anyhow!("{}", e))?;

    let mut where_parts = Vec::new();
    for (i, (pk_col, pk_val)) in pk_values.iter().enumerate() {
        args.add(pk_val.as_str())
            .map_err(|e| anyhow::anyhow!("{}", e))?;
        where_parts.push(format!("{}::text = ${}", quote_ident(pk_col), i + 2));
    }

    let sql = format!(
        "UPDATE {}.{} SET {} = $1 WHERE {}",
        quote_ident(schema),
        quote_ident(table),
        quote_ident(col),
        where_parts.join(" AND "),
    );

    sqlx::query_with(&sql, args).execute(pool).await?;
    Ok(())
}

fn quote_ident(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// Returns `(tables, views)` for the given schema.
pub async fn list_schema_objects(
    pool: &PgPool,
    schema: &str,
) -> Result<(Vec<String>, Vec<String>)> {
    let rows = sqlx::query_as::<_, TableRow>(
        r#"
        SELECT table_name, table_type
        FROM information_schema.tables
        WHERE table_schema = $1
          AND table_type IN ('BASE TABLE', 'VIEW')
        ORDER BY table_name
        "#,
    )
    .bind(schema)
    .fetch_all(pool)
    .await?;

    let mut tables = Vec::new();
    let mut views = Vec::new();
    for row in rows {
        if row.table_type == "BASE TABLE" {
            tables.push(row.table_name);
        } else {
            views.push(row.table_name);
        }
    }
    Ok((tables, views))
}
