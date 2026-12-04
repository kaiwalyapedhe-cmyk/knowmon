use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn var(key: &str) -> String {
    env::var(key).unwrap_or_default()
}

fn var_or(key: &str, default: &str) -> String {
    let v = var(key);
    if v.is_empty() {
        default.to_string()
    } else {
        v
    }
}

fn truthy(key: &str) -> bool {
    matches!(
        var(key).to_lowercase().as_str(),
        "true" | "1" | "yes" | "on"
    )
}

#[derive(Clone, Debug, Default)]
pub struct LdapCfg {
    pub url: String,
    pub base_dn: String,
    pub bind_dn: String,
    pub bind_password: String,
    pub user_filter: String,
    pub team_lead_group_dn: String,
}

#[derive(Clone, Debug)]
pub struct SmtpCfg {
    pub host: String,
    pub port: u16,
    pub security: String,
    pub username: String,
    pub password: String,
    pub from: String,
}

impl Default for SmtpCfg {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 587,
            security: "starttls".into(),
            username: String::new(),
            password: String::new(),
            from: String::new(),
        }
    }
}

impl SmtpCfg {
    pub fn configured(&self) -> bool {
        !self.host.is_empty() && !self.from.is_empty()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Integrations {
    pub dev_login: bool,
    pub ldap: LdapCfg,
    pub smtp: SmtpCfg,
}

impl Integrations {
    pub fn ldap_enabled(&self) -> bool {
        (!self.ldap.url.is_empty() && !self.ldap.base_dn.is_empty()) || self.dev_login
    }

    pub fn from_env() -> Self {
        let app_env = var_or("APP_ENV", "production").to_lowercase();
        let dev_login = if app_env == "production" {
            if truthy("DEV_LOGIN") {
                tracing::warn!("DEV_LOGIN=true ignored in production environment");
            }
            false
        } else {
            truthy("DEV_LOGIN")
        };
        Self {
            dev_login,
            ldap: LdapCfg {
                url: var("LDAP_URL"),
                base_dn: var("LDAP_BASE_DN"),
                bind_dn: var("LDAP_BIND_DN"),
                bind_password: var("LDAP_BIND_PASSWORD"),
                user_filter: var("LDAP_USER_FILTER"),
                team_lead_group_dn: var("LDAP_TEAM_LEAD_GROUP_DN"),
            },
            smtp: SmtpCfg {
                host: var("SMTP_HOST"),
                port: var_or("SMTP_PORT", "587").parse().unwrap_or(587),
                security: var_or("SMTP_SECURITY", "starttls"),
                username: var("SMTP_USERNAME"),
                password: var("SMTP_PASSWORD"),
                from: var("SMTP_FROM"),
            },
        }
    }
}

/// S3-compatible object storage (MinIO in the Compose stack).
#[derive(Clone, Debug, Default)]
pub struct S3Cfg {
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    pub access_key: String,
    pub secret_key: String,
}

/// Where recordings and attachments are kept. Nothing leaves the deployment unless
/// `INTEGRATION_PROXY_URL` is set on purpose.
#[derive(Clone, Debug, Default)]
pub enum StorageCfg {
    S3(S3Cfg),
    Proxy(String),
    #[default]
    Disabled,
}

impl StorageCfg {
    pub fn from_env() -> Self {
        let endpoint = var("S3_ENDPOINT").trim().trim_end_matches('/').to_string();
        let proxy = var("INTEGRATION_PROXY_URL")
            .trim()
            .trim_end_matches('/')
            .to_string();
        debug_assert!(!endpoint.ends_with('/'));
        debug_assert!(!proxy.ends_with('/'));
        if !endpoint.is_empty() {
            return Self::S3(S3Cfg {
                endpoint,
                bucket: var_or("S3_BUCKET", "knowmon-media"),
                region: var_or("S3_REGION", "us-east-1"),
                access_key: var("S3_ACCESS_KEY"),
                secret_key: var("S3_SECRET_KEY"),
            });
        }
        if proxy.is_empty() {
            Self::Disabled
        } else {
            Self::Proxy(format!("{proxy}/objstore/api/v1/storage"))
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub db_pool_max: u32,
    pub port: u16,
    pub app_env: String,
    pub env: String,
    pub cors_origins: Vec<String>,
    pub ldap_jwt_secret: String,
    pub admin_emails: Vec<String>,
    pub clerk_publishable_key: String,
    pub clerk_secret_key: String,
    pub llm_key: String,
    pub llm_base_url: String,
    pub llm_model: String,
    pub webhook_cron_secret: String,
    pub env_file: PathBuf,
    pub static_dir: PathBuf,
    pub storage: StorageCfg,
    pub trusted_proxy_hops: usize,
    pub app_name: String,
    pub integrations: Arc<Integrations>,
}

impl Config {
    pub fn from_env() -> Self {
        let app_env = var_or("APP_ENV", "production").to_lowercase();
        let publishable = var("CLERK_PUBLISHABLE_KEY");
        let cors = var_or(
            "CORS_ORIGINS",
            "http://localhost:3001,http://localhost:3005",
        );
        let static_dir = env::var("STATIC_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("../frontend/build"));
        let env_file = env::var("ENV_FILE")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("../backend/.env"));
        Self {
            database_url: var_or(
                "DATABASE_URL",
                "postgres://postgres:postgres@127.0.0.1:5432/cadence_cx",
            ),
            db_pool_max: var_or("DB_POOL_MAX", "20").parse().unwrap_or(20),
            port: var_or("PORT", "8050").parse().unwrap_or(8050),
            app_env,
            env: if publishable.starts_with("pk_live_") {
                "live".into()
            } else {
                "preview".into()
            },
            cors_origins: cors.split(',').map(|s| s.trim().to_string()).collect(),
            ldap_jwt_secret: var("LDAP_JWT_SECRET"),
            admin_emails: var("ADMIN_EMAIL")
                .split(',')
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect(),
            clerk_publishable_key: publishable,
            clerk_secret_key: var("CLERK_SECRET_KEY"),
            llm_key: var("EMERGENT_LLM_KEY"),
            llm_base_url: var("LLM_BASE_URL"),
            llm_model: var_or("LLM_MODEL", "claude-opus-5-5"),
            webhook_cron_secret: var("WEBHOOK_CRON_SECRET"),
            env_file,
            static_dir,
            storage: StorageCfg::from_env(),
            trusted_proxy_hops: var_or("TRUSTED_PROXY_HOPS", "1").parse().unwrap_or(1),
            app_name: "cadence-cx".into(),
            integrations: Arc::new(Integrations::from_env()),
        }
    }

    pub fn is_production(&self) -> bool {
        self.app_env == "production"
    }

    pub fn validate_security(&self) -> Result<(), String> {
        if !self.is_production() {
            return Ok(());
        }
        let secret = self.ldap_jwt_secret.trim();
        let weak_markers = [
            "super-secret",
            "local-dev",
            "changeme",
            "default",
            "secret123",
        ];
        if secret.len() < 32
            || weak_markers
                .iter()
                .any(|m| secret.to_lowercase().contains(m))
        {
            return Err("LDAP_JWT_SECRET must be at least 32 characters and not a default/dev placeholder in production".into());
        }
        if self.cors_origins.iter().any(|o| o == "*") {
            tracing::warn!("CORS_ORIGINS=* in production; configure explicit allowed origins for strict security");
        }
        Ok(())
    }

    pub fn clerk_enabled(&self) -> bool {
        !self.clerk_publishable_key.is_empty() && !self.clerk_secret_key.is_empty()
    }

    pub fn clerk_is_production(&self) -> bool {
        self.clerk_publishable_key.starts_with("pk_live_")
    }
}

/// Keys the Integrations screen may write, and the only ones read back from `ENV_FILE`.
const SETTINGS_PREFIXES: [&str; 2] = ["LDAP_", "SMTP_"];

fn is_setting(key: &str) -> bool {
    debug_assert!(!key.contains('='), "keys are split before this check");
    key != "LDAP_JWT_SECRET" && SETTINGS_PREFIXES.iter().any(|p| key.starts_with(p))
}

/// Apply settings saved from the UI. They win over the process environment, because
/// Compose always defines these variables, even when they are empty.
pub fn load_saved_settings(path: &Path) -> Result<usize, String> {
    if !path.exists() {
        return Ok(0);
    }
    let entries = dotenvy::from_path_iter(path).map_err(|e| e.to_string())?;
    let mut applied = 0usize;
    for entry in entries {
        let (key, value) = entry.map_err(|e| e.to_string())?;
        if is_setting(&key) {
            env::set_var(&key, &value);
            applied += 1;
        }
    }
    debug_assert!(path.is_file());
    Ok(applied)
}

/// Quote a value so dotenv parsers read back exactly what was saved (DNs and passwords
/// contain spaces, `#` and `$`).
fn quote_env_value(value: &str) -> String {
    debug_assert!(!value.contains(['\n', '\r']), "rejected by the caller");
    let plain = value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_-.,:/@=+%".contains(c));
    let quoted = if plain {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', r"'\''"))
    };
    debug_assert!(quoted.len() >= value.len());
    quoted
}

/// Replace or append `updates`, keeping every other line (comments included) untouched.
fn merge_env_lines(existing: &str, updates: &[(String, String)]) -> String {
    debug_assert!(updates.iter().all(|(k, _)| is_setting(k)));
    let key_of = |line: &str| line.split_once('=').map(|(k, _)| k.trim().to_string());
    let mut lines: Vec<String> = existing
        .lines()
        .filter(|line| {
            let key = key_of(line);
            !updates.iter().any(|(k, _)| key.as_deref() == Some(k))
        })
        .map(str::to_string)
        .collect();
    lines.extend(
        updates
            .iter()
            .map(|(k, v)| format!("{k}={}", quote_env_value(v))),
    );
    debug_assert!(lines.len() >= updates.len());
    format!("{}\n", lines.join("\n"))
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Persist settings saved from the UI. The file holds passwords, so it is owner-only.
pub fn update_env_file(path: &Path, updates: &[(String, String)]) -> std::io::Result<()> {
    if updates.iter().any(|(_, v)| v.contains(['\n', '\r', '\0'])) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "values must be a single line",
        ));
    }
    let existing = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(err),
    };
    let merged = merge_env_lines(&existing, updates);
    debug_assert!(merged.ends_with('\n'));
    debug_assert!(!updates.is_empty());
    std::fs::write(path, merged)?;
    restrict_permissions(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_rejects_weak_jwt_secret() {
        let mut cfg = Config::from_env();
        cfg.app_env = "production".into();
        cfg.ldap_jwt_secret = "super-secret-ldap-jwt-key-for-local-dev-12345".into();
        assert!(cfg.validate_security().is_err());

        cfg.ldap_jwt_secret = (0..40).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
        assert!(cfg.validate_security().is_ok());
    }

    #[test]
    fn saved_settings_survive_a_round_trip() {
        let path = env::temp_dir().join(format!("{}.env", crate::util::new_id()));
        std::fs::write(&path, "# keep me\nLDAP_JWT_SECRET=abc\nSMTP_HOST=old\n").unwrap();
        let tricky = "p a$s#w'o\"r\\d";
        let updates = [
            ("SMTP_HOST".to_string(), "mail.example.com".to_string()),
            ("SMTP_PASSWORD".to_string(), tricky.to_string()),
        ];
        update_env_file(&path, &updates).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# keep me") && text.contains("LDAP_JWT_SECRET=abc"));
        assert!(!text.contains("old"));
        let parsed: Vec<(String, String)> = dotenvy::from_path_iter(&path)
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert!(parsed.contains(&updates[0]) && parsed.contains(&updates[1]));

        let injected = [("SMTP_HOST".to_string(), "x\nAPP_ENV=dev".to_string())];
        assert!(update_env_file(&path, &injected).is_err());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn saved_settings_cannot_override_secrets() {
        assert!(is_setting("LDAP_BIND_PASSWORD") && is_setting("SMTP_HOST"));
        assert!(!is_setting("LDAP_JWT_SECRET") && !is_setting("APP_ENV"));
    }
}
