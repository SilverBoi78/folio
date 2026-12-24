use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

pub const CONFIG_FILE: &str = "folio.toml";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub listen: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_url: Option<String>,
    pub open_signup: bool,
    pub attachment_quota_mb: u64,
    pub session_days: u32,
    pub self_signed_tls: bool,
    pub web: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            listen: "127.0.0.1:8080".into(),
            public_url: None,
            open_signup: false,
            attachment_quota_mb: 1024,
            session_days: 90,
            self_signed_tls: false,
            web: true,
        }
    }
}

impl Config {
    pub fn load(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join(CONFIG_FILE);
        let mut config = match std::fs::read_to_string(&path) {
            Ok(text) => {
                Self::parse(&text).map_err(|e| Error::Config(format!("{}: {e}", path.display())))?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e.into()),
        };
        config.apply_env(|key| std::env::var(key).ok())?;
        config.check()?;
        Ok(config)
    }

    pub fn parse(text: &str) -> std::result::Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("the config always serializes")
    }

    pub fn apply_env(&mut self, var: impl Fn(&str) -> Option<String>) -> Result<()> {
        let bad = |key: &str, value: &str| Error::Config(format!("{key}={value} is not valid"));
        if let Some(v) = var("FOLIO_LISTEN") {
            self.listen = v;
        }
        if let Some(v) = var("FOLIO_PUBLIC_URL") {
            self.public_url = Some(v).filter(|v| !v.trim().is_empty());
        }
        let flag = |key: &str, v: &str| match v.trim() {
            "1" | "true" | "yes" => Ok(true),
            "0" | "false" | "no" | "" => Ok(false),
            _ => Err(bad(key, v)),
        };
        if let Some(v) = var("FOLIO_OPEN_SIGNUP") {
            self.open_signup = flag("FOLIO_OPEN_SIGNUP", &v)?;
        }
        if let Some(v) = var("FOLIO_WEB") {
            self.web = flag("FOLIO_WEB", &v)?;
        }
        if let Some(v) = var("FOLIO_SELF_SIGNED_TLS") {
            self.self_signed_tls = flag("FOLIO_SELF_SIGNED_TLS", &v)?;
        }
        if let Some(v) = var("FOLIO_ATTACHMENT_QUOTA_MB") {
            self.attachment_quota_mb = v
                .trim()
                .parse()
                .map_err(|_| bad("FOLIO_ATTACHMENT_QUOTA_MB", &v))?;
        }
        if let Some(v) = var("FOLIO_SESSION_DAYS") {
            self.session_days = v
                .trim()
                .parse()
                .map_err(|_| bad("FOLIO_SESSION_DAYS", &v))?;
        }
        Ok(())
    }

    pub fn check(&mut self) -> Result<()> {
        if self.session_days == 0 {
            return Err(Error::Config("session_days must be at least 1".into()));
        }
        if let Some(url) = &mut self.public_url {
            let trimmed = url.trim().trim_end_matches('/').to_owned();
            if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
                return Err(Error::Config(format!(
                    "public_url must start with https:// (got {url})"
                )));
            }
            *url = trimmed;
        }
        Ok(())
    }

    pub fn base_url(&self) -> String {
        match &self.public_url {
            Some(url) => url.clone(),
            None => format!(
                "{}://{}",
                if self.self_signed_tls {
                    "https"
                } else {
                    "http"
                },
                crate::tls::shown_host(&self.listen)
            ),
        }
    }

    pub fn attachment_quota(&self) -> u64 {
        self.attachment_quota_mb.saturating_mul(1024 * 1024)
    }

    pub fn session_ms(&self) -> i64 {
        i64::from(self.session_days) * 86_400_000
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn missing_keys_use_defaults() {
        let config = Config::parse("open_signup = true").unwrap();
        assert!(config.open_signup);
        assert_eq!(config.listen, "127.0.0.1:8080");
        assert_eq!(config.attachment_quota(), 1024 * 1024 * 1024);
    }

    #[test]
    fn unknown_keys_are_an_error() {
        assert!(Config::parse("opn_signup = true").is_err());
    }

    #[test]
    fn written_config_reads_back() {
        let config = Config {
            public_url: Some("https://notes.example.com".into()),
            ..Config::default()
        };
        assert_eq!(Config::parse(&config.to_toml()).unwrap(), config);
    }

    #[test]
    fn environment_overrides_the_file() {
        let env: HashMap<&str, &str> = [
            ("FOLIO_LISTEN", "0.0.0.0:8080"),
            ("FOLIO_PUBLIC_URL", "https://notes.example.com/"),
            ("FOLIO_OPEN_SIGNUP", "true"),
            ("FOLIO_ATTACHMENT_QUOTA_MB", "50"),
        ]
        .into();
        let mut config = Config::default();
        config
            .apply_env(|k| env.get(k).map(|v| v.to_string()))
            .unwrap();
        config.check().unwrap();
        assert_eq!(config.listen, "0.0.0.0:8080");
        assert_eq!(config.base_url(), "https://notes.example.com");
        assert!(config.open_signup);
        assert_eq!(config.attachment_quota_mb, 50);

        let mut config = Config::default();
        assert!(
            config
                .apply_env(|k| (k == "FOLIO_OPEN_SIGNUP").then(|| "maybe".into()))
                .is_err()
        );
    }

    #[test]
    fn public_url_needs_a_scheme() {
        let mut config = Config {
            public_url: Some("notes.example.com".into()),
            ..Config::default()
        };
        assert!(config.check().is_err());
    }

    #[test]
    fn without_a_public_url_links_use_the_listen_address() {
        assert_eq!(Config::default().base_url(), "http://127.0.0.1:8080");
        let lan = Config {
            listen: "0.0.0.0:8443".into(),
            self_signed_tls: true,
            ..Config::default()
        };
        let url = lan.base_url();
        assert!(
            url.starts_with("https://") && url.ends_with(":8443"),
            "{url}"
        );
        assert!(!url.contains("0.0.0.0"), "{url}");
    }

    #[test]
    fn self_signed_tls_can_be_turned_on_from_the_environment() {
        let mut config = Config::default();
        config
            .apply_env(|k| (k == "FOLIO_SELF_SIGNED_TLS").then(|| "yes".into()))
            .unwrap();
        assert!(config.self_signed_tls);
    }
}
