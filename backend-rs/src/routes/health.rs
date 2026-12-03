//! Health, liveness, readiness, and Prometheus-compatible metrics endpoints.

use crate::state::AppState;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route("/health/live", get(liveness))
        .route("/health/ready", get(readiness))
        .route("/metrics", get(metrics))
}

async fn liveness() -> Json<Value> {
    Json(json!({ "status": "ok", "service": "cadence-cx-server" }))
}

async fn readiness(State(st): State<AppState>) -> (StatusCode, Json<Value>) {
    let db_ok = sqlx::query("SELECT 1").execute(&st.db).await.is_ok();
    if db_ok {
        (
            StatusCode::OK,
            Json(json!({
                "status": "ready",
                "database": "connected",
                "service": "cadence-cx-server"
            })),
        )
    } else {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "status": "degraded",
                "database": "unreachable",
                "service": "cadence-cx-server"
            })),
        )
    }
}

async fn health(State(st): State<AppState>) -> (StatusCode, Json<Value>) {
    readiness(State(st)).await
}

async fn metrics(State(st): State<AppState>) -> Response {
    let db_up = i32::from(sqlx::query("SELECT 1").execute(&st.db).await.is_ok());
    let pool_size = st.db.size();
    let pool_idle = st.db.num_idle();
    let body = format!(
        "# HELP cadence_db_up PostgreSQL connectivity (1 = up, 0 = down)\n\
         # TYPE cadence_db_up gauge\n\
         cadence_db_up {db_up}\n\
         # HELP cadence_db_pool_connections Total PostgreSQL pool connections\n\
         # TYPE cadence_db_pool_connections gauge\n\
         cadence_db_pool_connections {pool_size}\n\
         # HELP cadence_db_pool_idle Idle PostgreSQL pool connections\n\
         # TYPE cadence_db_pool_idle gauge\n\
         cadence_db_pool_idle {pool_idle}\n"
    );
    Response::builder()
        .status(StatusCode::OK)
        .header(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )
        .body(axum::body::Body::from(body))
        .unwrap_or_default()
}
