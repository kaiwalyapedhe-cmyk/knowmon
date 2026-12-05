pub mod audits;
pub mod auth_ldap;
pub mod clerk;
pub mod digest;
pub mod health;
pub mod integrations;
pub mod interactions;
pub mod kb;
pub mod misc;
pub mod performance;
pub mod qa;
pub mod transmon;
pub mod users;

use crate::state::AppState;
use axum::Router;

pub fn api_router() -> Router<AppState> {
    Router::new()
        .merge(health::router())
        .merge(users::router())
        .merge(qa::forms_router())
        .merge(qa::qa_ops_router())
        .merge(transmon::router())
        .merge(audits::router())
        .merge(interactions::router())
        .merge(kb::router())
        .merge(misc::router())
        .merge(performance::router())
        .merge(digest::router())
        .merge(integrations::router())
        .merge(auth_ldap::router())
        .merge(clerk::router())
}
