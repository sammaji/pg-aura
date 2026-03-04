use anyhow::Result;
use sqlx::{postgres::PgConnectOptions, PgPool};

use crate::config::ConnectionConfig;

pub async fn connect(config: &ConnectionConfig) -> Result<PgPool> {
    let opts = PgConnectOptions::new()
        .host(&config.host)
        .port(config.port)
        .database(&config.database)
        .username(&config.username)
        .password(&config.password);

    let pool = PgPool::connect_with(opts).await?;
    Ok(pool)
}
