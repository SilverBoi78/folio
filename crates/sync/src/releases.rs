use std::time::Duration;

use serde::Deserialize;

use crate::{Error, Result};

const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Release {
    pub version: String,
    #[serde(default)]
    pub notes: Option<String>,
}

pub async fn newer_than(current: &str, url: &str) -> Result<Option<Release>> {
    let unreachable = |_: reqwest::Error| {
        Error::Network(
            "the update server couldn't be reached. Check your connection and try again".into(),
        )
    };
    let release: Release = crate::api::http_client(None)?
        .get(url)
        .timeout(TIMEOUT)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(unreachable)?
        .json()
        .await
        .map_err(unreachable)?;
    Ok(Some(release).filter(|r| is_newer(&r.version, current)))
}

fn is_newer(version: &str, current: &str) -> bool {
    match (numbers(version), numbers(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn numbers(version: &str) -> Option<[u64; 3]> {
    let version = version.trim().trim_start_matches('v');
    let mut parts = version.split(['-', '+']).next()?.split('.');
    let mut next = || parts.next()?.parse().ok();
    Some([next()?, next()?, next()?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(is_newer("v2.0.0", "1.9.9"));
        assert!(!is_newer("1.0.1", "1.0.1"));
        assert!(!is_newer("1.0.0", "1.0.1"));
        assert!(!is_newer("soon", "1.0.1"));
    }
}
