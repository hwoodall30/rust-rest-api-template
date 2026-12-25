//! Every environment variable the server reads, read once at startup. A missing or invalid
//! variable fails the process here, never a request later.

use std::time::Duration;

use anyhow::{Context, bail};
use axum::http::HeaderValue;

pub struct Config {
    pub port: u16,
    pub database_url: String,
    pub db_max_connections: u32,
    pub dev_bearer_token: String,
    pub http: HttpConfig,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            port: optional("PORT", 3000)?,
            database_url: required("DATABASE_URL")?,
            db_max_connections: optional("DB_MAX_CONNECTIONS", 10)?,
            dev_bearer_token: required("DEV_BEARER_TOKEN")?,
            http: HttpConfig::from_env()?,
        })
    }
}

/// Settings for the global middleware stack in `middleware::apply`.
#[derive(Debug, Clone)]
pub struct HttpConfig {
    /// A request still running after this gets a 503, and its handler is cancelled.
    pub request_timeout: Duration,
    /// Largest request body accepted; a larger one gets a 413.
    pub body_limit_bytes: usize,
    /// Browser origins allowed to call the API. Empty: same-origin only.
    pub cors_allowed_origins: Vec<HeaderValue>,
}

impl Default for HttpConfig {
    fn default() -> Self {
        Self {
            request_timeout: Duration::from_secs(30),
            body_limit_bytes: 1024 * 1024,
            cors_allowed_origins: Vec::new(),
        }
    }
}

impl HttpConfig {
    fn from_env() -> anyhow::Result<Self> {
        let defaults = Self::default();
        Ok(Self {
            request_timeout: Duration::from_secs(optional(
                "REQUEST_TIMEOUT_SECS",
                defaults.request_timeout.as_secs(),
            )?),
            body_limit_bytes: optional("BODY_LIMIT_BYTES", defaults.body_limit_bytes)?,
            cors_allowed_origins: cors_origins(
                &std::env::var("CORS_ALLOWED_ORIGINS").unwrap_or_default(),
            )?,
        })
    }
}

/// A comma-separated list of exact origins, such as `https://app.example.com`.
fn cors_origins(value: &str) -> anyhow::Result<Vec<HeaderValue>> {
    value
        .split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .map(|origin| {
            if origin == "*" {
                bail!("CORS_ALLOWED_ORIGINS must list exact origins, not *");
            }
            HeaderValue::from_str(origin)
                .with_context(|| format!("CORS_ALLOWED_ORIGINS has an invalid origin: {origin:?}"))
        })
        .collect()
}

fn required(name: &str) -> anyhow::Result<String> {
    std::env::var(name).with_context(|| format!("{name} is not set"))
}

fn optional<T: std::str::FromStr>(name: &str, default: T) -> anyhow::Result<T> {
    match std::env::var(name) {
        Ok(value) => value
            .parse()
            .map_err(|_| anyhow::anyhow!("{name} has an invalid value: {value:?}")),
        Err(_) => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::cors_origins;

    #[test]
    fn cors_origins_are_trimmed_and_wildcards_refused() {
        let origins = cors_origins(" https://a.example , https://b.example,").unwrap();
        assert_eq!(origins, ["https://a.example", "https://b.example"]);
        assert!(cors_origins("").unwrap().is_empty());
        assert!(cors_origins("*").is_err());
    }
}
