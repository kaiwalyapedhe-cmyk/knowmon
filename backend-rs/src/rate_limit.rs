//! Configurable per-IP, per-category sliding-window API rate limiter.

use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use axum::Json;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const MAX_TRACKED_KEYS: usize = 20_000;
const WINDOW: Duration = Duration::from_secs(60);

#[derive(Clone, Debug)]
pub struct RateLimits {
    pub auth_per_min: u64,
    pub upload_per_min: u64,
    pub ai_per_min: u64,
    pub export_search_per_min: u64,
    pub general_per_min: u64,
}

impl RateLimits {
    pub fn from_env() -> Self {
        let parse = |key: &str, default: u64| -> u64 {
            std::env::var(key)
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .filter(|v| *v > 0)
                .unwrap_or(default)
        };
        Self {
            auth_per_min: parse("RATE_LIMIT_AUTH_PER_MIN", 20),
            upload_per_min: parse("RATE_LIMIT_UPLOAD_PER_MIN", 30),
            ai_per_min: parse("RATE_LIMIT_AI_PER_MIN", 30),
            export_search_per_min: parse("RATE_LIMIT_EXPORT_PER_MIN", 60),
            general_per_min: parse("RATE_LIMIT_GENERAL_PER_MIN", 300),
        }
    }
}

#[derive(Clone)]
pub struct RateLimiter {
    limits: RateLimits,
    buckets: Arc<Mutex<HashMap<String, (u64, Instant)>>>,
}

impl RateLimiter {
    pub fn new(limits: RateLimits) -> Self {
        Self {
            limits,
            buckets: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn classify(&self, method: &str, path: &str) -> (&'static str, u64) {
        if path.starts_with("/api/auth/ldap/login") || path.starts_with("/api/auth/refresh") {
            ("auth", self.limits.auth_per_min)
        } else if path.starts_with("/api/qa-ops/transmon/import")
            || (method == "POST" && path == "/api/interactions")
        {
            ("upload", self.limits.upload_per_min)
        } else if path.starts_with("/api/kb/ask")
            || path.starts_with("/api/trees/generate")
            || path.starts_with("/api/courses/generate")
        {
            ("ai", self.limits.ai_per_min)
        } else if path.starts_with("/api/qa-ops/transmon/export")
            || path.starts_with("/api/kb/search")
        {
            ("export", self.limits.export_search_per_min)
        } else {
            ("general", self.limits.general_per_min)
        }
    }

    pub async fn check(&self, key: &str, max_req: u64) -> Result<u64, u64> {
        let now = Instant::now();
        let mut map = self.buckets.lock().await;
        if map.len() >= MAX_TRACKED_KEYS {
            map.retain(|_, (_, start)| now.duration_since(*start) < WINDOW);
        }
        let entry = map.entry(key.to_string()).or_insert((0, now));
        if now.duration_since(entry.1) >= WINDOW {
            *entry = (1, now);
            return Ok(max_req.saturating_sub(1));
        }
        if entry.0 >= max_req {
            let retry = WINDOW
                .saturating_sub(now.duration_since(entry.1))
                .as_secs()
                .max(1);
            return Err(retry);
        }
        entry.0 += 1;
        Ok(max_req.saturating_sub(entry.0))
    }
}

fn client_ip(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .or_else(|| headers.get("x-real-ip"))
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("direct")
        .to_string()
}

pub async fn rate_limit_middleware(
    State(limiter): State<RateLimiter>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let path = req.uri().path().to_string();
    if !path.starts_with("/api/") || path.starts_with("/api/health") {
        return next.run(req).await;
    }
    let method = req.method().as_str().to_string();
    let (bucket, limit) = limiter.classify(&method, &path);
    let ip = client_ip(req.headers());
    let key = format!("{bucket}:{ip}");

    match limiter.check(&key, limit).await {
        Ok(_remaining) => next.run(req).await,
        Err(retry_after) => {
            let mut resp = (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({ "detail": "Rate limit exceeded. Try again later." })),
            )
                .into_response();
            if let Ok(val) = retry_after.to_string().parse() {
                resp.headers_mut().insert(header::RETRY_AFTER, val);
            }
            resp
        }
    }
}

use axum::response::IntoResponse;

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rate_limiter_blocks_after_limit() {
        let limiter = RateLimiter::new(RateLimits {
            auth_per_min: 2,
            upload_per_min: 5,
            ai_per_min: 5,
            export_search_per_min: 5,
            general_per_min: 10,
        });
        assert!(limiter.check("auth:1.2.3.4", 2).await.is_ok());
        assert!(limiter.check("auth:1.2.3.4", 2).await.is_ok());
        assert!(limiter.check("auth:1.2.3.4", 2).await.is_err());
        assert!(limiter.check("auth:5.6.7.8", 2).await.is_ok());
    }
}
