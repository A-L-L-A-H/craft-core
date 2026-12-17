//! A shared-secret middleware for the desktop sidecar.
//!
//! When `API_TOKEN` is set, every request must present it as a bearer token.
//! The desktop app generates a fresh token per launch and passes it to the
//! sidecar, so nothing else on the machine can talk to it.

use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use loco_rs::controller::middleware::MiddlewareLayer;
use loco_rs::{app::AppContext, Result};

/// The header the token is read from.
///
/// It is separate from `Authorization`, which carries the session token: the
/// sidecar token identifies the process, the session token identifies the
/// user.
const TOKEN_HEADER: &str = "x-craft-zero-token";

/// The middleware that enforces the shared secret.
#[derive(Debug, Clone, Default)]
pub struct ApiToken {
    /// The expected token. An empty token disables the check.
    pub token: String,
}

impl ApiToken {
    /// Whether the check is active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        !self.token.trim().is_empty()
    }

    /// The token configured through the environment.
    fn from_env() -> Self {
        Self {
            token: std::env::var("API_TOKEN").unwrap_or_default(),
        }
    }
}

impl MiddlewareLayer for ApiToken {
    fn name(&self) -> &'static str {
        "api_token"
    }

    fn is_enabled(&self) -> bool {
        self.is_active()
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        Ok(serde_json::json!({ "enabled": self.is_active() }))
    }

    fn apply(&self, app: axum::Router<AppContext>) -> Result<axum::Router<AppContext>> {
        let expected = self.token.clone();

        Ok(app.layer(axum::middleware::from_fn(
            move |headers: HeaderMap, request: axum::extract::Request, next: Next| {
                let expected = expected.clone();
                async move {
                    check(&expected, &headers)?;
                    Ok::<_, Response>(next.run(request).await)
                }
            },
        )))
    }
}

/// Compare the presented token with the expected one.
fn check(expected: &str, headers: &HeaderMap) -> std::result::Result<(), Response> {
    let presented = headers
        .get(TOKEN_HEADER)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();

    if presented.is_empty() {
        return Err(axum::http::StatusCode::UNAUTHORIZED.into_response());
    }

    if !constant_time_eq(presented.as_bytes(), expected.as_bytes()) {
        return Err(axum::http::StatusCode::UNAUTHORIZED.into_response());
    }

    Ok(())
}

/// Compare two byte slices without leaking the position of the first
/// difference through timing.
fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// Build the middleware from the environment.
#[must_use]
pub fn from_env() -> ApiToken {
    ApiToken::from_env()
}
