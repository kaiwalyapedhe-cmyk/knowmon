//! Company login: local passwords, Active Directory / LDAP, JWT + refresh token rotation,
//! brute-force lockout, session revocation, and authentication auditing.

use crate::auth::{
    bearer_token, issue_session, sha256_hex, verify_ldap_token, verify_password, Member,
};
use crate::db::{self, Query as DbQuery};
use crate::error::{ApiResult, AppError};
use crate::ldap;
use crate::models::LdapLogin;
use crate::state::AppState;
use crate::util::{
    as_doc, doc_bool, doc_str, effective_role, new_id, now, utc_from_days, Document, DEFAULT_ROLE,
};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

const MAX_FAILURES: u64 = 5;
const LOCK_MINUTES: i64 = 15;
const REFRESH_TTL_DAYS: i64 = 7;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/ldap/config", get(config))
        .route("/auth/ldap/login", post(login))
        .route("/auth/refresh", post(refresh_session))
        .route("/auth/logout", post(logout))
        .route("/auth/sessions", get(list_sessions))
}

async fn config(State(st): State<AppState>) -> Json<Value> {
    let integrations = st.integrations.read().await.clone();
    let ldap_ok = !integrations.ldap.url.is_empty() && !integrations.ldap.base_dn.is_empty();
    let enabled = ldap_ok || (integrations.dev_login && !st.cfg.is_production());
    Json(json!({ "enabled": enabled }))
}

async fn audit_auth(st: &AppState, event: &str, actor: &str, detail: &str) {
    let doc = as_doc(json!({
        "id": new_id(),
        "category": "auth",
        "event": event,
        "actor": actor,
        "detail": detail,
        "at": now(),
    }));
    let _ = db::insert(&st.db, "audit_logs", doc).await;
}

async fn check_lockout(st: &AppState, key: &str) -> ApiResult<()> {
    let since = (chrono::Utc::now() - chrono::Duration::minutes(LOCK_MINUTES))
        .to_rfc3339_opts(chrono::SecondsFormat::Micros, false);
    let failures = db::count(
        &st.db,
        "ldap_failures",
        as_doc(json!({ "username": key, "at": { "$gte": since } })),
    )
    .await?;
    if failures >= MAX_FAILURES {
        audit_auth(
            st,
            "login_locked",
            key,
            "Account temporarily locked due to failed attempts",
        )
        .await;
        return Err(AppError::new(
            axum::http::StatusCode::TOO_MANY_REQUESTS,
            format!("Too many attempts. Try again in {LOCK_MINUTES} minutes."),
        ));
    }
    Ok(())
}

async fn record_failure(st: &AppState, key: &str, reason: &str) {
    let _ = db::insert(
        &st.db,
        "ldap_failures",
        as_doc(json!({ "username": key, "at": now() })),
    )
    .await;
    audit_auth(st, "login_failed", key, reason).await;
}

async fn clear_failures(st: &AppState, key: &str) {
    let _ = db::delete_many(&st.db, "ldap_failures", as_doc(json!({ "username": key }))).await;
}

async fn create_auth_session(
    st: &AppState,
    user_id: &str,
    role: &str,
    name: &str,
) -> ApiResult<Json<Value>> {
    let (token, expires_at, jti) = issue_session(&st.cfg.ldap_jwt_secret, user_id)?;
    let refresh_raw = format!("{}.{}", new_id(), new_id());
    let refresh_hash = sha256_hex(&refresh_raw);
    let sess = as_doc(json!({
        "id": &jti,
        "user_id": user_id,
        "refresh_hash": &refresh_hash,
        "revoked": false,
        "expires_at": utc_from_days(REFRESH_TTL_DAYS),
        "created_at": now(),
        "last_used_at": now(),
    }));
    db::insert(&st.db, "auth_sessions", sess).await?;
    Ok(Json(json!({
        "token": token,
        "refresh_token": refresh_raw,
        "expires_at": expires_at,
        "role": role,
        "name": name,
    })))
}

async fn try_local_login(
    st: &AppState,
    key: &str,
    password: &str,
) -> ApiResult<Option<Json<Value>>> {
    let local = db::find_one(
        &st.db,
        "users",
        as_doc(json!({ "$or": [ { "email": key }, { "username": key }, { "user_id": key } ] })),
    )
    .await?;
    let Some(user) = local.filter(|u| u.contains_key("password_hash")) else {
        return Ok(None);
    };
    if doc_bool(&user, "disabled") {
        audit_auth(
            st,
            "login_disabled",
            key,
            "Disabled local account login blocked",
        )
        .await;
        return Err(AppError::forbidden(
            "This account has been deactivated. Please contact an administrator.",
        ));
    }
    if !verify_password(password, &doc_str(&user, "password_hash")) {
        record_failure(st, key, "Invalid local password").await;
        return Err(AppError::unauthorized("Invalid username or password"));
    }
    clear_failures(st, key).await;
    let uid = doc_str(&user, "user_id");
    let role = effective_role(user.get("role"));
    let name = doc_str(&user, "name");
    let display = if name.is_empty() {
        key.to_string()
    } else {
        name
    };
    audit_auth(st, "login_success", &uid, "Local password login").await;
    Ok(Some(create_auth_session(st, &uid, &role, &display).await?))
}

async fn authenticate_directory(
    st: &AppState,
    integrations: &crate::config::Integrations,
    key: &str,
    raw_user: &str,
    password: &str,
    ldap_configured: bool,
    dev_allowed: bool,
) -> ApiResult<ldap::LdapUser> {
    if ldap_configured {
        return match ldap::authenticate(&integrations.ldap, raw_user, password).await {
            Err(err) => Err(AppError::upstream(format!(
                "Company directory is unreachable: {err}"
            ))),
            Ok(None) => {
                record_failure(st, key, "Invalid LDAP credentials").await;
                Err(AppError::unauthorized("Invalid username or password"))
            }
            Ok(Some(user)) => {
                clear_failures(st, key).await;
                Ok(user)
            }
        };
    }
    if !dev_allowed {
        return Err(AppError::unauthorized("Authentication failed"));
    }
    let local_part = key.split('@').next().unwrap_or("");
    let name = local_part.replace('.', " ").trim().to_string();
    Ok(ldap::LdapUser {
        dn: format!("uid={key},ou=users,dc=local"),
        email: if key.contains('@') {
            key.to_string()
        } else {
            format!("{key}@local.invalid")
        },
        name: if name.is_empty() {
            "Local User".to_string()
        } else {
            name
        },
        member_of: Vec::new(),
        manager_dn: String::new(),
    })
}

/// Account id of a directory user. Derived from the DN, so a manager can be linked before
/// they have signed in themselves.
pub fn directory_user_id(dn: &str) -> String {
    debug_assert!(!dn.trim().is_empty());
    let id = format!("ldap_{}", &sha256_hex(&dn.trim().to_lowercase())[..24]);
    debug_assert_eq!(id.len(), 29);
    id
}

/// Team lead taken from the directory's `manager` attribute, unless an admin set one by hand.
fn directory_team_lead(existing: Option<&Document>, info: &ldap::LdapUser) -> Document {
    debug_assert!(!info.dn.is_empty());
    let manual = existing.is_some_and(|ex| doc_str(ex, "team_lead_source") == "manual");
    if manual || info.manager_dn.is_empty() || info.manager_dn.eq_ignore_ascii_case(&info.dn) {
        return Document::new();
    }
    let lead = as_doc(json!({
        "team_lead_id": directory_user_id(&info.manager_dn),
        "team_lead_source": "directory",
    }));
    debug_assert_eq!(lead.len(), 2);
    lead
}

async fn upsert_directory_user(
    st: &AppState,
    integrations: &crate::config::Integrations,
    info: &ldap::LdapUser,
) -> ApiResult<(String, String)> {
    let uid = directory_user_id(&info.dn);
    let lead_group = integrations.ldap.team_lead_group_dn.to_lowercase();
    let existing = db::find_one(&st.db, "users", as_doc(json!({ "user_id": &uid }))).await?;
    if let Some(ref ex) = existing {
        if doc_bool(ex, "disabled") {
            audit_auth(
                st,
                "login_disabled",
                &uid,
                "Disabled LDAP account login blocked",
            )
            .await;
            return Err(AppError::forbidden(
                "This account has been deactivated. Please contact an administrator.",
            ));
        }
    }
    let role = if let Some(ref ex) = existing {
        effective_role(ex.get("role"))
    } else if !lead_group.is_empty() && info.member_of.iter().any(|g| g.contains(&lead_group)) {
        "team_lead".to_string()
    } else {
        DEFAULT_ROLE.to_string()
    };

    let team = directory_team_lead(existing.as_ref(), info);
    if existing.is_none() {
        let mut doc = as_doc(json!({
            "user_id": &uid, "email": info.email.to_lowercase(), "name": &info.name,
            "auth": "ldap", "env": st.env_name(), "role": &role, "disabled": false, "created_at": now(),
        }));
        doc.extend(team);
        db::insert(&st.db, "users", doc).await?;
    } else {
        let mut fields = as_doc(json!({
            "email": info.email.to_lowercase(), "name": &info.name, "auth": "ldap", "env": st.env_name(),
        }));
        fields.extend(team);
        db::set_fields(&st.db, "users", as_doc(json!({ "user_id": &uid })), fields).await?;
    }
    Ok((uid, role))
}

async fn login(State(st): State<AppState>, Json(body): Json<LdapLogin>) -> ApiResult<Json<Value>> {
    let integrations = st.integrations.read().await.clone();
    let ldap_configured =
        !integrations.ldap.url.is_empty() && !integrations.ldap.base_dn.is_empty();
    let dev_allowed = integrations.dev_login && !st.cfg.is_production();
    if body.username.trim().is_empty() || body.password.is_empty() {
        return Err(AppError::bad("Enter your username and password"));
    }
    let key = body.username.trim().to_lowercase();
    check_lockout(&st, &key).await?;

    if let Some(resp) = try_local_login(&st, &key, &body.password).await? {
        return Ok(resp);
    }
    if !ldap_configured && !dev_allowed {
        return Err(AppError::not_found("Company login is not configured"));
    }
    let info = authenticate_directory(
        &st,
        &integrations,
        &key,
        body.username.trim(),
        &body.password,
        ldap_configured,
        dev_allowed,
    )
    .await?;
    let (uid, role) = upsert_directory_user(&st, &integrations, &info).await?;
    audit_auth(&st, "login_success", &uid, "LDAP directory login").await;
    create_auth_session(&st, &uid, &role, &info.name).await
}

#[derive(Deserialize)]
struct RefreshIn {
    refresh_token: String,
}

async fn refresh_session(
    State(st): State<AppState>,
    Json(body): Json<RefreshIn>,
) -> ApiResult<Json<Value>> {
    if body.refresh_token.trim().is_empty() {
        return Err(AppError::unauthorized("Missing refresh token"));
    }
    let hash = sha256_hex(body.refresh_token.trim());
    let sess = db::find_one(
        &st.db,
        "auth_sessions",
        as_doc(json!({ "refresh_hash": &hash })),
    )
    .await?
    .ok_or_else(|| AppError::unauthorized("Invalid refresh token"))?;
    if doc_bool(&sess, "revoked") || doc_str(&sess, "expires_at") < now() {
        return Err(AppError::unauthorized("Refresh token expired or revoked"));
    }
    let uid = doc_str(&sess, "user_id");
    let user = db::find_one(&st.db, "users", as_doc(json!({ "user_id": &uid })))
        .await?
        .ok_or_else(|| AppError::unauthorized("User not found"))?;
    if doc_bool(&user, "disabled") {
        return Err(AppError::forbidden("Account is disabled"));
    }
    // Rotate: revoke old session and issue new pair
    db::set_fields(
        &st.db,
        "auth_sessions",
        as_doc(json!({ "id": doc_str(&sess, "id") })),
        as_doc(json!({ "revoked": true, "revoked_at": now() })),
    )
    .await?;
    let role = effective_role(user.get("role"));
    let name = doc_str(&user, "name");
    audit_auth(&st, "token_refresh", &uid, "Refresh token rotated").await;
    create_auth_session(&st, &uid, &role, &name).await
}

async fn logout(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    if let Some(tok) = bearer_token(&headers) {
        if let Some((uid, Some(jti))) = verify_ldap_token(&st.cfg.ldap_jwt_secret, &tok) {
            db::set_fields(
                &st.db,
                "auth_sessions",
                as_doc(json!({ "id": &jti })),
                as_doc(json!({ "revoked": true, "revoked_at": now() })),
            )
            .await?;
            audit_auth(&st, "logout", &uid, "Session revoked on logout").await;
        }
    }
    Ok(Json(json!({ "ok": true })))
}

async fn list_sessions(
    State(st): State<AppState>,
    Member(m): Member,
) -> ApiResult<Json<Vec<Document>>> {
    let uid = doc_str(&m, "user_id");
    let sessions = db::find(
        &st.db,
        "auth_sessions",
        DbQuery::new(as_doc(json!({ "user_id": &uid, "revoked": false })))
            .project(as_doc(json!({ "refresh_hash": 0 })))
            .limit(50),
    )
    .await?;
    Ok(Json(sessions))
}
