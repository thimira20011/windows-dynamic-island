//! Shared HTTP client pool for outbound keyless APIs, BYOK AI streaming, and update checks.
//!
//! Sharing a single `reqwest::Client` avoids rebuilding the `rustls` root certificate store,
//! DNS resolver, and TCP connection pool on every request.

use std::sync::OnceLock;
use std::time::Duration;

use crate::error::{IslandError, Result};

static HTTP_CLIENT: OnceLock<std::result::Result<reqwest::Client, String>> = OnceLock::new();

/// Returns a lazily initialized, globally shared [`reqwest::Client`].
///
/// Callers should apply per-request `.timeout(...)` on each [`reqwest::RequestBuilder`] rather
/// than creating ephemeral clients.
///
/// # Errors
///
/// Returns [`IslandError::Network`] if TLS initialization fails.
pub fn shared_http_client() -> Result<&'static reqwest::Client> {
    let res = HTTP_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .pool_idle_timeout(Duration::from_secs(30))
            .pool_max_idle_per_host(2)
            .user_agent(concat!(
                "WindowsDynamicIsland/",
                env!("CARGO_PKG_VERSION"),
                " (https://github.com/thimira20011/windows-dynamic-island)"
            ))
            .build()
            .map_err(|e| e.to_string())
    });

    match res {
        Ok(client) => Ok(client),
        Err(msg) => Err(IslandError::Network(msg.clone())),
    }
}
