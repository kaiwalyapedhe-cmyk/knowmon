#![warn(clippy::all)]
#![allow(dead_code)]

mod ai;
mod audit_score;
mod auth;
mod bq;
mod config;
mod db;
mod error;
mod ldap;
mod mailer;
mod models;
mod rate_limit;
mod routes;
mod seed;
mod state;
mod storage;
mod util;

use axum::extract::DefaultBodyLimit;
use axum::http::{header, HeaderName, HeaderValue, Method, Request};
use axum::middleware::{self, Next};
use axum::response::Response;
use std::sync::Arc;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tracing_subscriber::EnvFilter;

const MAX_BODY_BYTES: usize = 30 * 1024 * 1024;

async fn security_headers(req: Request<axum::body::Body>, next: Next) -> Response {
    let req_id = req
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .unwrap_or_else(util::new_id);

    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    if let Ok(val) = HeaderValue::from_str(&req_id) {
        headers.insert(HeaderName::from_static("x-request-id"), val);
    }
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(self), geolocation=()"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; font-src 'self' https://fonts.gstatic.com data:; img-src 'self' data: blob: https:; connect-src 'self' https:; frame-ancestors 'none'; object-src 'none'; base-uri 'self';",
        ),
    );
    headers.insert(
        header::STRICT_TRANSPORT_SECURITY,
        HeaderValue::from_static("max-age=31536000; includeSubDomains"),
    );
    res
}

fn build_cors(cfg: &config::Config) -> CorsLayer {
    if cfg.cors_origins.iter().any(|o| o == "*") {
        CorsLayer::new()
            .allow_origin(Any)
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
                Method::OPTIONS,
            ])
            .allow_headers(Any)
    } else {
        let origins: Vec<HeaderValue> = cfg
            .cors_origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        CorsLayer::new()
            .allow_origin(origins)
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
                Method::OPTIONS,
            ])
            .allow_headers([
                header::AUTHORIZATION,
                header::CONTENT_TYPE,
                HeaderName::from_static("x-request-id"),
            ])
            .allow_credentials(true)
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("Shutdown signal received, draining connections");
}

fn build_app(cfg: Arc<config::Config>, state: state::AppState) -> axum::Router {
    let static_dir = cfg.static_dir.clone();
    let index = static_dir.join("index.html");
    let spa = ServeDir::new(&static_dir).fallback(ServeFile::new(&index));
    let limiter =
        rate_limit::RateLimiter::new(rate_limit::RateLimits::from_env(), cfg.trusted_proxy_hops);

    axum::Router::new()
        .nest("/api", routes::api_router())
        .fallback_service(spa)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(build_cors(&cfg))
        .layer(middleware::from_fn_with_state(
            limiter,
            rate_limit::rate_limit_middleware,
        ))
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .layer(
            tower_http::set_header::SetResponseHeaderLayer::if_not_present(
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-store"),
            ),
        )
}

/// Load `.env` files before logging is configured (they may set `RUST_LOG`).
/// Returns the problems found, so they can be logged afterwards.
fn load_environment() -> Vec<String> {
    let mut problems = Vec::with_capacity(3);
    for result in [dotenvy::from_filename("../backend/.env"), dotenvy::dotenv()] {
        match result {
            Err(err) if !err.not_found() => problems.push(format!(".env file ignored: {err}")),
            _ => {}
        }
    }
    if let Ok(path) = std::env::var("ENV_FILE") {
        if let Err(err) = config::load_saved_settings(std::path::Path::new(&path)) {
            problems.push(format!("saved settings in {path} ignored: {err}"));
        }
    }
    debug_assert!(problems.len() <= 3);
    debug_assert!(problems.iter().all(|p| !p.is_empty()));
    problems
}

/// Connect and bring the schema up to date. A failed migration is fatal: serving requests
/// on a half-migrated schema loses or corrupts data.
async fn open_database(cfg: &config::Config) -> Result<db::Db, Box<dyn std::error::Error>> {
    debug_assert!(!cfg.database_url.is_empty());
    debug_assert!(cfg.db_pool_max > 0);
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(cfg.db_pool_max)
        .acquire_timeout(std::time::Duration::from_secs(10))
        .connect(&cfg.database_url)
        .await?;
    if let Err(err) = sqlx::migrate!("./migrations").run(&db).await {
        tracing::error!("database migration failed, refusing to start: {err}");
        return Err(err.into());
    }
    db::ensure_indexes(&db).await;
    if let Err(err) = seed::seed(&db).await {
        tracing::error!("seed failed: {}", err.detail);
    }
    Ok(db)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let env_problems = load_environment();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    for problem in &env_problems {
        tracing::warn!("{problem}");
    }

    let cfg = Arc::new(config::Config::from_env());
    if let Err(msg) = cfg.validate_security() {
        tracing::error!("Security configuration validation failed: {msg}");
        return Err(msg.into());
    }
    let db = open_database(&cfg).await?;
    let state = state::AppState::new(db, cfg.clone());
    storage::log_status(&state).await;

    let app = build_app(cfg.clone(), state);
    debug_assert!(cfg.port > 0);
    debug_assert!(!cfg.app_env.is_empty());
    let addr = format!("0.0.0.0:{}", cfg.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(
        "Cadence CX (Rust) listening on http://{addr} (env={}, spa={})",
        cfg.app_env,
        cfg.static_dir.display()
    );
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}
