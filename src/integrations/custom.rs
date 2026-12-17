//! Extensible HTTPS metadata feed integration for custom update sources.
//!
//! Security boundary:
//! - Only HTTPS URLs are permitted (validated via `validate_https_url`).
//! - Only structured version metadata JSON is read; UpdateHub NEVER downloads or
//!   executes binaries from custom sources or runs arbitrary commands received over HTTP.

use crate::core::models::CustomSourceConfig;
use crate::utils::security::validate_https_url;
use anyhow::{Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tracing::{debug, warn};

/// Schema expected from a custom HTTPS version feed JSON document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomFeedManifest {
    pub packages: Vec<CustomFeedPackage>,
}

/// Single package metadata entry inside a custom HTTPS version feed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomFeedPackage {
    pub package_id: String,
    pub name: String,
    pub latest_version: String,
}

/// Resolved update metadata coming from an enabled custom HTTPS source.
#[derive(Debug, Clone)]
pub struct CustomUpdateCandidate {
    pub source_name: String,
    pub package_id: String,
    pub name: String,
    pub latest_version: String,
}

/// Queries all enabled custom HTTPS sources for latest version metadata.
pub async fn fetch_custom_source_metadata(
    sources: &[CustomSourceConfig],
) -> Vec<CustomUpdateCandidate> {
    let enabled: Vec<&CustomSourceConfig> = sources.iter().filter(|s| s.enabled).collect();
    if enabled.is_empty() {
        return Vec::new();
    }

    let client = match Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(format!("UpdateHub/{}", crate::APP_VERSION))
        .build()
    {
        Ok(c) => c,
        Err(err) => {
            warn!(error = %err, "Failed to initialize HTTP client for custom sources");
            return Vec::new();
        }
    };

    let mut results = Vec::new();
    for src in enabled {
        match fetch_single_feed(&client, src).await {
            Ok(mut items) => {
                debug!(source = %src.name, count = items.len(), "Fetched custom source feed");
                results.append(&mut items);
            }
            Err(err) => {
                warn!(source = %src.name, error = %err, "Skipping custom source due to error");
            }
        }
    }
    results
}

async fn fetch_single_feed(
    client: &Client,
    source: &CustomSourceConfig,
) -> Result<Vec<CustomUpdateCandidate>> {
    let safe_url = validate_https_url(&source.manifest_url)?;

    let response = client
        .get(&safe_url)
        .send()
        .await
        .with_context(|| format!("Failed HTTP request to {}", source.name))?
        .error_for_status()
        .with_context(|| format!("Non-success HTTP status from {}", source.name))?;

    let manifest: CustomFeedManifest = response
        .json()
        .await
        .with_context(|| format!("Invalid JSON manifest from {}", source.name))?;

    Ok(manifest
        .packages
        .into_iter()
        .filter(|p| !p.package_id.trim().is_empty() && !p.latest_version.trim().is_empty())
        .map(|p| CustomUpdateCandidate {
            source_name: source.name.clone(),
            package_id: p.package_id,
            name: p.name,
            latest_version: p.latest_version,
        })
        .collect())
}
