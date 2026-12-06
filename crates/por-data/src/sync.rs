use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::art::{ArtIndex, REPOE_POE2_BASE_URL};
use crate::DataError;

#[derive(Debug, Clone)]
pub struct SyncConfig {
    pub cache_dir: PathBuf,
    /// PoB2 TreeData version folder (e.g. "0_5", "0_4", "0_3").
    pub pob2_tree_version: String,
    pub fetch_repoe_gems: bool,
    /// Build `item_art.json` (item/unique/gem image index) from RePoE.
    pub fetch_item_art: bool,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            cache_dir: PathBuf::from("data_cache"),
            pob2_tree_version: "0_5".to_string(),
            fetch_repoe_gems: true,
            fetch_item_art: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SyncReport {
    pub tree_path: PathBuf,
    pub tree_bytes: usize,
    pub repoe_gems_path: Option<PathBuf>,
    pub repoe_gems_bytes: usize,
    pub item_art_path: Option<PathBuf>,
    /// (bases, uniques, gems) indexed for item images.
    pub item_art_counts: (usize, usize, usize),
    pub repoe_version: Option<String>,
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

    // 2. RePoE PoE2 skill gems (stats merge + gem icons)
    let gems_dest = config.cache_dir.join("repoe_gems.json");
    let (repoe_gems_path, repoe_gems_bytes) = if config.fetch_repoe_gems || config.fetch_item_art {
        let gems_url = format!("{REPOE_POE2_BASE_URL}/skill_gems.min.json");
        match download_to_file(&client, &gems_url, &gems_dest).await {
            Ok(bytes) => (Some(gems_dest.clone()), bytes),
            Err(err) => {
                tracing::warn!(%err, "Optional RePoE skill_gems.json sync failed; built-in skills remain available");
                (None, 0)
            }
        }
    } else {
        (None, 0)
    };

    // 3. RePoE item art index (base items + uniques + gem icons)
    let mut item_art_path = None;
    let mut item_art_counts = (0, 0, 0);
    let mut repoe_version = None;
    if config.fetch_item_art {
        match build_art_index(&client, repoe_gems_path.as_deref()).await {
            Ok(index) => {
                let dest = config.cache_dir.join("item_art.json");
                index.save_json(&dest)?;
                item_art_counts = (index.bases.len(), index.uniques.len(), index.gems.len());
                repoe_version = Some(index.version.clone()).filter(|v| !v.is_empty());
                item_art_path = Some(dest);
            }
            Err(err) => {
                tracing::warn!(%err, "RePoE item art sync failed; built-in item art snapshot remains available");
            }
        }
    }

    Ok(SyncReport {
        tree_path: config.cache_dir.join("tree.json"),
        tree_bytes,
        repoe_gems_path,
        repoe_gems_bytes,
        item_art_path,
        item_art_counts,
        repoe_version,
    })
}

/// Download RePoE PoE2 `base_items`, `uniques`, `skill_gems` and the site file listing,
/// and build an [`ArtIndex`] containing only art that RePoE actually hosts.
/// `cached_gems` lets callers reuse an already-downloaded `skill_gems.json`.
pub async fn build_art_index(
    client: &reqwest::Client,
    cached_gems: Option<&Path>,
) -> Result<ArtIndex, DataError> {
    let get = |file: &'static str| {
        let url = format!("{REPOE_POE2_BASE_URL}/{file}");
        async move {
            let bytes = client
                .get(&url)
                .send()
                .await?
                .error_for_status()?
                .bytes()
                .await?;
            Ok::<Value, DataError>(serde_json::from_slice(&bytes)?)
        }
    };
    let gems = async {
        match cached_gems {
            Some(p) => Ok(serde_json::from_slice(&fs::read(p)?)?),
            None => get("skill_gems.min.json").await,
        }
    };
    let (bases, uniques, gems, listing) = tokio::try_join!(
        get("base_items.min.json"),
        get("uniques.min.json"),
        gems,
        get("index.json"),
    )?;
    let version = fetch_repoe_version(client).await.unwrap_or_default();
    let mut index = ArtIndex::from_repoe(&bases, &uniques, &gems, version);
    let removed = index.retain_hosted(&listing);
    tracing::info!(
        bases = index.bases.len(),
        uniques = index.uniques.len(),
        gems = index.gems.len(),
        removed_unhosted = removed,
        "Built RePoE item art index"
    );
    Ok(index)
}

/// RePoE's landing page title carries the game version ("RePoE - PoE2 version 0.5.5.10").
async fn fetch_repoe_version(client: &reqwest::Client) -> Option<String> {
    let html = client
        .get(format!("{REPOE_POE2_BASE_URL}/"))
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;
    let rest = &html[html.find("PoE2 version ")? + "PoE2 version ".len()..];
    let v: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    (!v.is_empty()).then_some(v)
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
