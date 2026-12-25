//! The composition root: the one place that reads the environment, opens the pool and picks
//! concrete implementations. Everything else receives them through `AppState`.

use std::sync::Arc;

use anyhow::Context;
use server::{
    app::build_router, config::Config, shared::auth::StaticTokenVerifier, state::AppState,
};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,tower_http=debug".into()),
        )
        .init();
    let config = Config::from_env()?;

    let db = PgPoolOptions::new()
        .max_connections(config.db_max_connections)
        .connect(&config.database_url)
        .await
        .context("connecting to the database")?;
    sqlx::migrate!()
        .run(&db)
        .await
        .context("running migrations")?;

    let state = AppState {
        db,
        // Development stand-in. Swap for a real `TokenVerifier` (JWT, session store, …).
        verifier: Arc::new(StaticTokenVerifier::single_admin(config.dev_bearer_token)),
    };

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", config.port)).await?;
    tracing::info!(port = config.port, "listening");
    axum::serve(listener, build_router(state, &config.http))
        .with_graceful_shutdown(async {
            tokio::signal::ctrl_c().await.ok();
        })
        .await?;
    Ok(())
}
