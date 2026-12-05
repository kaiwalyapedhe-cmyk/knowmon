use crate::db;
use crate::error::{ApiResult, AppError};
use crate::state::AppState;
use crate::util::*;
use crate::util::{as_doc, json, Document, Value};
use axum::async_trait;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::HeaderMap;
use base64::Engine;
use hmac::{Hmac, Mac};
use num_bigint::BigUint;
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

// ---------- Password hashing (PBKDF2-HMAC-SHA256, compatible with the Python hashes) ----------

fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(password).expect("hmac accepts any key length");
    mac.update(salt);
    mac.update(&1u32.to_be_bytes());
    let mut u: [u8; 32] = mac.finalize().into_bytes().into();
    let mut out = u;
    for _ in 1..iterations {
        let mut mac = HmacSha256::new_from_slice(password).expect("hmac accepts any key length");
        mac.update(&u);
        u = mac.finalize().into_bytes().into();
        for (i, byte) in u.iter().enumerate() {
            out[i] ^= byte;
        }
    }
    out.to_vec()
}

pub fn hash_password(password: &str) -> String {
    use rand::RngCore;
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    let hash = pbkdf2_sha256(password.as_bytes(), &salt, 100_000);
    format!("pbkdf2_sha256${}${}", hex::encode(salt), hex::encode(hash))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

pub fn verify_password(password: &str, hashed: &str) -> bool {
    if password.is_empty() || hashed.is_empty() {
        return false;
    }
    let parts: Vec<&str> = hashed.split('$').collect();
    if parts.len() != 3 || parts[0] != "pbkdf2_sha256" {
        return false;
    }
    let Ok(salt) = hex::decode(parts[1]) else {
        return false;
    };
    let Ok(expected) = hex::decode(parts[2]) else {
        return false;
    };
    let calc = pbkdf2_sha256(password.as_bytes(), &salt, 100_000);
    constant_time_eq(&expected, &calc)
}

// ---------- Base64url / HS256 helpers ----------

fn b64url_decode(input: &str) -> Option<Vec<u8>> {
    let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    engine
        .decode(input)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(input))
        .ok()
}

fn b64url_encode(input: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(input)
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("hmac accepts any key length");
    mac.update(msg);
    mac.finalize().into_bytes().to_vec()
}

fn json_part(token: &str, index: usize) -> Option<serde_json::Value> {
    let part = token.split('.').nth(index)?;
    serde_json::from_slice(&b64url_decode(part)?).ok()
}

fn token_alg(token: &str) -> Option<String> {
    json_part(token, 0)?
        .get("alg")?
        .as_str()
        .map(|s| s.to_string())
}

// ---------- LDAP session tokens (HS256) ----------

pub fn issue_session(secret: &str, user_id: &str) -> ApiResult<(String, String, String)> {
    if secret.is_empty() {
        return Err(AppError::internal("LDAP_JWT_SECRET is not configured"));
    }
    let jti = new_id();
    let iat = chrono::Utc::now().timestamp();
    let exp = (chrono::Utc::now() + chrono::Duration::hours(2)).timestamp();
    let header = json!({ "alg": "HS256", "typ": "JWT" });
    let claims = json!({ "sub": user_id, "iss": LDAP_ISSUER, "jti": &jti, "iat": iat, "exp": exp });
    let signing_input = format!(
        "{}.{}",
        b64url_encode(header.to_string().as_bytes()),
        b64url_encode(claims.to_string().as_bytes())
    );
    let signature = hmac_sha256(secret.as_bytes(), signing_input.as_bytes());
    let token = format!("{signing_input}.{}", b64url_encode(&signature));
    let expires_at = chrono::DateTime::<chrono::Utc>::from_timestamp(exp, 0)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Micros, false))
        .unwrap_or_default();
    Ok((token, expires_at, jti))
}

pub fn verify_ldap_token(secret: &str, token: &str) -> Option<(String, Option<String>)> {
    let mut parts = token.split('.');
    let (header, payload, signature) = (parts.next()?, parts.next()?, parts.next()?);
    let signing_input = format!("{header}.{payload}");
    let expected = hmac_sha256(secret.as_bytes(), signing_input.as_bytes());
    let signature = b64url_decode(signature)?;
    if !constant_time_eq(&expected, &signature) {
        return None;
    }
    let claims: serde_json::Value = serde_json::from_slice(&b64url_decode(payload)?).ok()?;
    if claims.get("iss")?.as_str()? != LDAP_ISSUER {
        return None;
    }
    let exp = claims.get("exp")?.as_i64()?;
    if exp < chrono::Utc::now().timestamp() {
        return None;
    }
    let sub = claims.get("sub")?.as_str()?.to_string();
    let jti = claims
        .get("jti")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    Some((sub, jti))
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get("cookie")?.to_str().ok()?;
    raw.split(';').find_map(|part| {
        let (k, v) = part.split_once('=')?;
        (k.trim() == name).then(|| v.trim().to_string())
    })
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get("authorization")?.to_str().ok()?;
    if raw.len() > 7 && raw[..7].eq_ignore_ascii_case("bearer ") {
        Some(raw[7..].trim().to_string())
    } else {
        None
    }
}

// ---------- Clerk ----------

struct ClerkProfile {
    email: String,
    name: String,
}

async fn clerk_profile(state: &AppState, user_id: &str) -> ApiResult<ClerkProfile> {
    if state.cfg.clerk_secret_key.is_empty() {
        return Err(AppError::unavailable("Clerk is not configured"));
    }
    let resp = state
        .http
        .get(format!("https://api.clerk.com/v1/users/{user_id}"))
        .bearer_auth(&state.cfg.clerk_secret_key)
        .header("User-Agent", "emergent-app")
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(AppError::upstream("Clerk profile lookup failed"));
    }
    let v: serde_json::Value = resp.json().await.unwrap_or_default();
    let emails = v
        .get("email_addresses")
        .and_then(|e| e.as_array())
        .cloned()
        .unwrap_or_default();
    let primary_id = v
        .get("primary_email_address_id")
        .and_then(|e| e.as_str())
        .unwrap_or("");
    let primary = emails
        .iter()
        .find(|e| e.get("id").and_then(|i| i.as_str()) == Some(primary_id))
        .or_else(|| emails.first());
    let email = primary
        .and_then(|e| e.get("email_address"))
        .and_then(|e| e.as_str())
        .unwrap_or("")
        .to_string();
    let first = v.get("first_name").and_then(|s| s.as_str()).unwrap_or("");
    let last = v.get("last_name").and_then(|s| s.as_str()).unwrap_or("");
    let combined = format!("{first} {last}").trim().to_string();
    let name = if combined.is_empty() {
        email.split('@').next().unwrap_or("").to_string()
    } else {
        combined
    };
    Ok(ClerkProfile { email, name })
}

/// DER prefix of a SHA-256 `DigestInfo` (RFC 8017, section 9.2, note 1).
const SHA256_DIGEST_INFO: [u8; 19] = [
    0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01, 0x05,
    0x00, 0x04, 0x20,
];
const MIN_RSA_BYTES: usize = 256;
const MAX_RSA_BYTES: usize = 1024;

/// The PKCS#1 v1.5 encoding of SHA-256(`message`) for a `k`-byte modulus (EMSA-PKCS1-v1_5).
fn emsa_pkcs1_sha256(message: &[u8], k: usize) -> Vec<u8> {
    debug_assert!(k >= MIN_RSA_BYTES);
    let hash = Sha256::digest(message);
    let tail = SHA256_DIGEST_INFO.len() + hash.len();
    let mut em = Vec::with_capacity(k);
    em.extend_from_slice(&[0x00, 0x01]);
    em.resize(k - tail - 1, 0xff);
    em.push(0x00);
    em.extend_from_slice(&SHA256_DIGEST_INFO);
    em.extend_from_slice(&hash);
    debug_assert_eq!(em.len(), k);
    em
}

/// RS256 (RSASSA-PKCS1-v1_5 with SHA-256) check of a JWT signature against a public key given
/// as modulus and exponent, as Clerk's JWKS publishes it (RFC 8017, section 8.2.2).
///
/// Only the public key is involved, so nothing secret can leak through timing. The expected
/// encoding is rebuilt and compared whole rather than parsed, which rules out the padding
/// parsing flaws behind forged RSA signatures. Keys outside 2048-8192 bits are refused.
fn rsa_verify_sha256(n: &[u8], e: &[u8], message: &[u8], signature: &[u8]) -> bool {
    debug_assert!(!message.is_empty());
    let modulus = BigUint::from_bytes_be(n);
    let exponent = BigUint::from_bytes_be(e);
    let k = modulus.bits().div_ceil(8) as usize;
    let odd = |v: &BigUint| v.bit(0);
    if !(MIN_RSA_BYTES..=MAX_RSA_BYTES).contains(&k)
        || signature.len() != k
        || !odd(&modulus)
        || !odd(&exponent)
        || exponent <= BigUint::from(1u8)
        || exponent >= modulus
    {
        return false;
    }
    let s = BigUint::from_bytes_be(signature);
    if s >= modulus {
        return false;
    }
    let m = s.modpow(&exponent, &modulus).to_bytes_be();
    let mut em = vec![0u8; k - m.len()];
    em.extend_from_slice(&m);
    debug_assert_eq!(em.len(), k);
    em == emsa_pkcs1_sha256(message, k)
}

async fn fetch_clerk_jwk(state: &AppState, kid: &str) -> ApiResult<(Vec<u8>, Vec<u8>)> {
    let invalid = || AppError::unauthorized("Invalid or expired session");
    let resp = state
        .http
        .get("https://api.clerk.com/v1/jwks")
        .bearer_auth(&state.cfg.clerk_secret_key)
        .header("User-Agent", "emergent-clerk-auth")
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(AppError::upstream("Clerk keys unavailable"));
    }
    let jwks: serde_json::Value = resp
        .json()
        .await
        .map_err(|_| AppError::upstream("Clerk keys unavailable"))?;
    let keys = jwks
        .get("keys")
        .and_then(|k| k.as_array())
        .cloned()
        .unwrap_or_default();
    let jwk = keys
        .iter()
        .find(|k| k.get("kid").and_then(|v| v.as_str()) == Some(kid))
        .ok_or_else(invalid)?;
    let modulus = jwk
        .get("n")
        .and_then(|v| v.as_str())
        .and_then(b64url_decode)
        .ok_or_else(invalid)?;
    let exponent = jwk
        .get("e")
        .and_then(|v| v.as_str())
        .and_then(b64url_decode)
        .ok_or_else(invalid)?;
    Ok((modulus, exponent))
}

async fn verify_clerk_token(state: &AppState, token: &str) -> ApiResult<serde_json::Value> {
    if state.cfg.clerk_secret_key.is_empty() {
        return Err(AppError::unavailable("Clerk is not configured"));
    }
    let invalid = || AppError::unauthorized("Invalid or expired session");
    let header = json_part(token, 0).ok_or_else(invalid)?;
    let kid = header.get("kid").and_then(|k| k.as_str()).unwrap_or("");
    let (modulus, exponent) = fetch_clerk_jwk(state, kid).await?;
    let mut parts = token.split('.');
    let (hdr_b64, payload_b64, sig_b64) = (
        parts.next().ok_or_else(invalid)?,
        parts.next().ok_or_else(invalid)?,
        parts.next().ok_or_else(invalid)?,
    );
    let signature = b64url_decode(sig_b64).ok_or_else(invalid)?;
    if !rsa_verify_sha256(
        &modulus,
        &exponent,
        format!("{hdr_b64}.{payload_b64}").as_bytes(),
        &signature,
    ) {
        return Err(invalid());
    }
    let claims: serde_json::Value =
        serde_json::from_slice(&b64url_decode(payload_b64).ok_or_else(invalid)?)
            .map_err(|_| invalid())?;
    if let Some(exp) = claims.get("exp").and_then(|v| v.as_i64()) {
        if exp + 5 < chrono::Utc::now().timestamp() {
            return Err(invalid());
        }
    }
    Ok(claims)
}

// ---------- Member resolution ----------

async fn finish_member(state: &AppState, mut member: Document) -> ApiResult<Document> {
    let uid = doc_str(&member, "user_id");
    let env_name = state.env_name().to_string();
    if doc_str(&member, "env") != env_name {
        db::set_fields(
            &state.db,
            "users",
            as_doc(json!( { "user_id": &uid })),
            as_doc(json!( { "env": &env_name })),
        )
        .await?;
    }
    let role = effective_role(member.get("role"));
    member.insert("role".to_string(), role);
    member.insert("env".to_string(), env_name);
    Ok(member)
}

async fn ldap_member(state: &AppState, uid: &str, jti: Option<&str>) -> ApiResult<Document> {
    if let Some(session_id) = jti {
        let sess = db::find_one(
            &state.db,
            "auth_sessions",
            as_doc(json!({ "id": session_id })),
        )
        .await?;
        if let Some(s) = sess {
            if doc_bool(&s, "revoked") {
                return Err(AppError::unauthorized("Session has been revoked"));
            }
        }
    }
    let member = db::find_one(&state.db, "users", as_doc(json!( { "user_id": uid }))).await?;
    match member {
        Some(m) if !doc_bool(&m, "disabled") => finish_member(state, m).await,
        _ => Err(AppError::unauthorized("Session no longer valid")),
    }
}

async fn clerk_member(state: &AppState, uid: &str) -> ApiResult<Document> {
    let mut member = db::find_one(&state.db, "users", as_doc(json!( { "user_id": uid }))).await?;
    let needs_profile = match &member {
        None => true,
        Some(m) => doc_str(m, "role").is_empty() || doc_str(m, "email").is_empty(),
    };
    if needs_profile {
        let prof = clerk_profile(state, uid).await?;
        let role = DEFAULT_ROLE;
        db::update(
            &state.db,
            "users",
            as_doc(json!( { "user_id": uid, "role": { "$in": [Value::Null, ""] } })),
            as_doc(json!( { "$set": { "role": role } })),
        )
        .await?;
        db::upsert_set(
            &state.db,
            "users",
            as_doc(json!({ "user_id": uid })),
            as_doc(json!({ "email": &prof.email, "name": &prof.name })),
            as_doc(json!({ "user_id": uid, "role": role, "created_at": now() })),
        )
        .await?;
        member = db::find_one(&state.db, "users", as_doc(json!( { "user_id": uid }))).await?;
    }
    match member {
        Some(m) => finish_member(state, m).await,
        None => Err(AppError::unauthorized("Not signed in")),
    }
}

pub async fn current_member(state: &AppState, headers: &HeaderMap) -> ApiResult<Document> {
    let token = bearer(headers);
    if let Some(tok) = token.as_deref() {
        if !state.cfg.ldap_jwt_secret.is_empty() && token_alg(tok).as_deref() == Some("HS256") {
            return match verify_ldap_token(&state.cfg.ldap_jwt_secret, tok) {
                Some((uid, jti)) => ldap_member(state, &uid, jti.as_deref()).await,
                None => Err(AppError::unauthorized("Invalid or expired session")),
            };
        }
    }
    let token = token
        .or_else(|| cookie_value(headers, "__session"))
        .ok_or_else(|| AppError::unauthorized("Not signed in"))?;
    let claims = verify_clerk_token(state, &token).await?;
    let uid = claims
        .get("sub")
        .and_then(|s| s.as_str())
        .ok_or_else(|| AppError::unauthorized("Invalid or expired session"))?;
    clerk_member(state, uid).await
}

pub fn role_of(member: &Document) -> String {
    effective_role(member.get("role"))
}

pub fn is_staff(member: &Document) -> bool {
    STAFF.contains(&role_of(member).as_str())
}

pub fn agent_scope(member: &Document) -> Document {
    if is_staff(member) {
        Document::new()
    } else {
        as_doc(json!( { "agent_id": doc_str(member, "user_id") }))
    }
}

pub fn ensure_role(member: &Document, allowed: &[&str]) -> ApiResult<()> {
    if allowed.contains(&role_of(member).as_str()) {
        Ok(())
    } else {
        Err(AppError::forbidden("Not allowed"))
    }
}

// ---------- Extractor wrappers ----------

#[derive(Debug, Clone)]
pub struct Member(pub Document);
#[derive(Debug, Clone)]
pub struct Staff(pub Document);
#[derive(Debug, Clone)]
pub struct Qa(pub Document);
#[derive(Debug, Clone)]
pub struct FormAdmin(pub Document);
#[derive(Debug, Clone)]
pub struct Admin(pub Document);

#[async_trait]
impl FromRequestParts<AppState> for Member {
    type Rejection = AppError;
    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        Ok(Member(current_member(state, &parts.headers).await?))
    }
}

#[async_trait]
impl FromRequestParts<AppState> for Staff {
    type Rejection = AppError;
    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let m = current_member(state, &parts.headers).await?;
        ensure_role(&m, &STAFF)?;
        Ok(Staff(m))
    }
}

#[async_trait]
impl FromRequestParts<AppState> for Qa {
    type Rejection = AppError;
    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let m = current_member(state, &parts.headers).await?;
        ensure_role(&m, &QA)?;
        Ok(Qa(m))
    }
}

#[async_trait]
impl FromRequestParts<AppState> for FormAdmin {
    type Rejection = AppError;
    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let m = current_member(state, &parts.headers).await?;
        ensure_role(&m, &FORM_ADMINS)?;
        Ok(FormAdmin(m))
    }
}

#[async_trait]
impl FromRequestParts<AppState> for Admin {
    type Rejection = AppError;
    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let m = current_member(state, &parts.headers).await?;
        ensure_role(&m, &ADMIN_ROLES)?;
        Ok(Admin(m))
    }
}

pub fn bearer_token(headers: &HeaderMap) -> Option<String> {
    bearer(headers)
}

pub fn sha256_hex(input: &str) -> String {
    sha256_hex_bytes(input.as_bytes())
}

pub fn sha256_hex_bytes(input: &[u8]) -> String {
    hex::encode(Sha256::digest(input))
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2048-bit key and signature made with OpenSSL (`openssl dgst -sha256 -sign`).
    const RS256_N: &str = "b4ee56ab08f441c74e53f8a362b2667b5631bec2f9343c5ed7a42788895d53a1d9822aa094ffe724312b8cbec0acd9edf7d6cc5d28eeef31cf2ea2b352bc602b8393259333b3730a5c5ac4ff5ad471adebd0d5068691dde5d0c9809d5a20d0ea364db8990146ed4b36e50ca81bc40bc793b6c04c5bbadcbb1046debd15e494f9f41dd7ca9df99c5f12482fd633b6fa95aefdb9a4e6050ea6e0075cb615e13853251f720c51cb314d74b5122f8d2ce43fc197da5a096ffc62c1154da13dadb68fdde54b12b32e1122bbf6a64765f28ce3da1ad5753712c34a0bd346ff86dfeabf0689c7b1045048d4d622aaf7d78f356b5583f0eb7fa04f4bcabed2041518dc91";
    const RS256_SIG: &str = "9d0133448767096221b508c30e6813069b592de712e6112ca4851f7a89f5a2d18ffe25f6923e3841521da34da102a61f10c63b00bf95301c30141c21ef4cab708b78bac33fd3e588dc84a39ea0c26af67a866fe8955859f6cbc7a1101ee243b3ce7d350360350bb91ffb9eedf2e25d7a35723a7b191f236a5b03980433f6975b6a34bddda047375b59b56dffe0c2d128e47afabe87746df7d4b56c4c2325c5368aa6214e4de506baa90e2341760f26c86638a5c77c46d34fe9bb173db78248fb7d694dd41c2b5347b311dd39cad1cfbbdb790d5d1d0a3eb3249d62048aee4703da10e933f71a8a4652a563b28f7ef08c7fa4e0085eb3e56887ca1a5be77510f6";
    /// Signing input `header.payload` of a token, built from JSON so the source holds no
    /// token-like text (secret scanners flag those).
    fn signing_input(payload: &str) -> Vec<u8> {
        let header = b64url_encode(br#"{"alg":"RS256"}"#);
        format!("{header}.{}", b64url_encode(payload.as_bytes())).into_bytes()
    }

    #[test]
    fn rs256_signature_check() {
        let n = hex::decode(RS256_N).unwrap();
        let sig = hex::decode(RS256_SIG).unwrap();
        let e = [1u8, 0, 1];
        let msg = signing_input(r#"{"sub":"user_123"}"#);
        assert!(rsa_verify_sha256(&n, &e, &msg, &sig));
        let forged = signing_input(r#"{"sub":"admin"}"#);
        assert!(!rsa_verify_sha256(&n, &e, &forged, &sig));
        let mut bad = sig.clone();
        bad[10] ^= 1;
        assert!(!rsa_verify_sha256(&n, &e, &msg, &bad));
        assert!(!rsa_verify_sha256(&n, &[3], &msg, &sig));
        assert!(!rsa_verify_sha256(&n[..128], &e, &msg, &sig[..128]));
        assert!(!rsa_verify_sha256(&[], &e, &msg, &sig));
    }

    #[test]
    fn password_hash_and_verify() {
        let hash = hash_password("Enterprise#2026!");
        assert!(hash.starts_with("pbkdf2_sha256$"));
        assert!(verify_password("Enterprise#2026!", &hash));
        assert!(!verify_password("wrong-password", &hash));
    }

    #[test]
    fn session_jwt_roundtrip_and_tamper_rejection() {
        let secret = sha256_hex("unit-test-jwt-signing-key");
        let wrong_secret = sha256_hex("unit-test-wrong-signing-key");
        let (tok, _exp, jti) = issue_session(&secret, "u_test_1").expect("issue_session");
        let parsed = verify_ldap_token(&secret, &tok).expect("verify_ldap_token");
        assert_eq!(parsed.0, "u_test_1");
        assert_eq!(parsed.1.as_deref(), Some(jti.as_str()));
        assert!(verify_ldap_token(&wrong_secret, &tok).is_none());
    }
}
