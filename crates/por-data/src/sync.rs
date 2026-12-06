use std::fs;
use std::path::{Path, PathBuf};

use crate::DataError;

#[derive(Debug, Clone)]
pub struct SyncConfig {
    pub cache_dir: PathBuf,
    /// PoB2 TreeData version folder (e.g. "0_5", "0_4", "0_3").
    pub pob2_tree_version: String,
    pub fetch_repoe_gems: bool,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            cache_dir: PathBuf::from("data_cache"),
            pob2_tree_version: "0_5".to_string(),
            fetch_repoe_gems: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SyncReport {
    pub tree_path: PathBuf,
    pub tree_bytes: usize,
    pub repoe_gems_path: Option<PathBuf>,
    pub repoe_gems_bytes: usize,
}

/// Download upstream PoE2 game data from `PathOfBuildingCommunity/PathOfBuilding-PoE2`
/// and `RePoE` (`repoe-fork.github.io/poe2/`) into `config.cache_dir`.
pub async fn sync_upstream_data(config: &SyncConfig) -> Result<SyncReport, DataError> {
    fs::create_dir_all(&config.cache_dir)?;

    let client = reqwest::Client::builder()
        .user_agent("PoR/0.1 (Path of Rust PoE2 Data Sync)")
        .build()?;

    // 1. Fetch PoB2 passive tree JSON
    let tree_url = format!(
        "https://raw.githubusercontent.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/dev/src/TreeData/{}/tree.json",
        config.pob2_tree_version
    );
    let tree_bytes = download_to_file(&client, &tree_url, &config.cache_dir.join("tree.json")).await?;

    // 2. Optionally fetch RePoE PoE2 gems.json
    let (repoe_gems_path, repoe_gems_bytes) = if config.fetch_repoe_gems {
        let gems_url = "https://repoe-fork.github.io/poe2/gems.json";
        let dest = config.cache_dir.join("repoe_gems.json");
        match download_to_file(&client, gems_url, &dest).await {
            Ok(bytes) => (Some(dest), bytes),
            Err(err) => {
                tracing::warn!(%err, "Optional RePoE gems.json sync failed; built-in skills remain available");
                (None, 0)
            }
        }
    } else {
        (None, 0)
    };

    Ok(SyncReport {
        tree_path: config.cache_dir.join("tree.json"),
        tree_bytes,
        repoe_gems_path,
        repoe_gems_bytes,
    })
}

async fn download_to_file(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
) -> Result<usize, DataError> {
    let bytes = client
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    fs::write(dest, &bytes)?;
    Ok(bytes.len())
}
