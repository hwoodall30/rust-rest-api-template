//! The authentication seam. `TokenVerifier` is the only thing that decides whether a token is
//! trustworthy; nothing else parses, decodes or inspects one. It is a trait because it is
//! external I/O that tests must fake; the database is not.
//!
//! The guards that use it (`require_auth`, and the `Caller` and `Admin` extractors) live in
//! `middleware/guards.rs`.

use std::collections::HashMap;

use async_trait::async_trait;
use axum::http::{HeaderMap, header::AUTHORIZATION};

pub const ADMIN_ROLE: &str = "admin";

/// The verified caller, as the rest of the server sees them.
#[derive(Debug, Clone)]
pub struct Caller {
    pub subject: String,
    pub roles: Vec<String>,
}

impl Caller {
    pub fn is_admin(&self) -> bool {
        self.roles.iter().any(|role| role == ADMIN_ROLE)
    }
}

#[async_trait]
pub trait TokenVerifier: Send + Sync {
    /// The caller's claims, or `None` for anything untrustworthy: unknown, expired, wrong
    /// issuer, malformed. Callers turn `None` into a 401, never into partial trust.
    async fn verify(&self, token: &str) -> Option<Caller>;
}

/// The token of an `Authorization: Bearer <token>` header.
pub fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

/// A fixed token table: the development stand-in, and the double the route tests use.
#[derive(Default)]
pub struct StaticTokenVerifier {
    callers: HashMap<String, Caller>,
}

impl StaticTokenVerifier {
    pub fn with(mut self, token: &str, subject: &str, roles: &[&str]) -> Self {
        let caller = Caller {
            subject: subject.to_string(),
            roles: roles.iter().map(|role| role.to_string()).collect(),
        };
        self.callers.insert(token.to_string(), caller);
        self
    }

    pub fn single_admin(token: String) -> Self {
        Self::default().with(&token, "dev", &[ADMIN_ROLE])
    }
}

#[async_trait]
impl TokenVerifier for StaticTokenVerifier {
    async fn verify(&self, token: &str) -> Option<Caller> {
        self.callers.get(token).cloned()
    }
}
