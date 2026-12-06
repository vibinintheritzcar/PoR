//! Item & gem artwork index built from [RePoE PoE2](https://repoe-fork.github.io/poe2/).
//!
//! RePoE exports every base item, unique and skill gem with the game's internal `.dds`
//! texture path (e.g. `Art/2DItems/Weapons/.../1HMace01.dds`) and hosts converted
//! `.png` / `.webp` renders at the same path. This module maps item names to those
//! paths so the bot and web UI can show item images.
//!
//! Resolution order for an item (see [`ArtIndex::resolve`]):
//! 1. Unique art by unique name (if the item is Unique/Relic or the name matches a unique)
//! 2. Base item art by exact base type
//! 3. Base item art by exact name (normal items, or bases pasted as names)
//! 4. Longest base name contained in the base type / name (magic items: "Heavy Wooden Club of the Whale")

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::DataError;

/// Root of the RePoE PoE2 export (JSON + converted art).
pub const REPOE_POE2_BASE_URL: &str = "https://repoe-fork.github.io/poe2";

/// Built-in snapshot generated from RePoE so item images work without `por sync`.
const BUILTIN_ART_JSON: &str = include_str!("../data/item_art.json");

/// Item classes that are never equipped/shown and only add noise to fuzzy matching.
const EXCLUDED_CLASSES: &[&str] = &[
    "HiddenItem",
    "Microtransaction",
    "GiftBox",
    "QuestItem",
    "HeistObjective",
    "HeistEquipmentTool",
    "HeistEquipmentWeapon",
    "HeistEquipmentUtility",
    "HeistEquipmentReward",
    "HeistContract",
    "HeistBlueprint",
    "ConventionTreasure",
    "InstanceLocalItem",
    "PantheonSoul",
    "UniqueFragment",
    "IncursionItem",
    "ArchnemesisMod",
    "LabyrinthTrinket",
    "LabyrinthItem",
    "LabyrinthMapItem",
    // Gems are indexed separately (skill icons) in `ArtIndex::gems`.
    "Active Skill Gem",
    "Support Skill Gem",
    "Meta Skill Gem",
    "UncutSkillGemStackable",
    "UncutSupportGemStackable",
    "UncutReservationGemStackable",
];

const EXCLUDED_DOMAINS: &[&str] = &["dummy", "heist_npc", "heist_area", "area", "incursion_limb"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    /// Lossless PNG (best for Discord embeds; ~5x larger).
    #[default]
    Png,
    /// WebP (best for the web UI).
    Webp,
}

impl ImageFormat {
    pub fn extension(self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Webp => "webp",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            ImageFormat::Png => "image/png",
            ImageFormat::Webp => "image/webp",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "png" => Some(ImageFormat::Png),
            "webp" => Some(ImageFormat::Webp),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtSource {
    Unique,
    Base,
    Gem,
}

/// One art entry: display name, item class, art path (without extension) and inventory size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtEntry {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub class: String,
    /// Art path without extension, e.g. `Art/2DItems/Amulets/Uniques/Astramentis`.
    pub art: String,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub w: u8,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub h: u8,
}

fn one() -> u8 {
    1
}
fn is_one(v: &u8) -> bool {
    *v == 1
}

/// A resolved image for an item or gem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtRef {
    pub source: ArtSource,
    /// The name of the base/unique/gem whose art was used.
    pub matched_name: String,
    /// Art path without extension (relative to the RePoE root / image cache root).
    pub art: String,
    /// Inventory width/height in cells (useful for aspect ratio in UIs).
    pub width: u8,
    pub height: u8,
}

impl ArtRef {
    /// Relative path including extension, e.g. `Art/2DItems/Rings/Ring1.webp`.
    pub fn path(&self, format: ImageFormat) -> String {
        format!("{}.{}", self.art, format.extension())
    }

    /// Absolute URL under `base_url` (RePoE by default, or your own mirror / `por-web` `/img`).
    pub fn url(&self, base_url: &str, format: ImageFormat) -> String {
        format!("{}/{}", base_url.trim_end_matches('/'), self.path(format))
    }
}

/// What we know about an item when looking up its image.
#[derive(Debug, Clone, Copy, Default)]
pub struct ItemArtQuery<'a> {
    pub name: &'a str,
    pub base_type: &'a str,
    /// True for Unique and Relic rarity.
    pub is_unique: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ArtIndex {
    /// RePoE / game version the index was built from (e.g. `0.5.5.10`).
    #[serde(default)]
    pub version: String,
    /// Lowercased base name → entry.
    pub bases: HashMap<String, ArtEntry>,
    /// Lowercased unique name → entry.
    pub uniques: HashMap<String, ArtEntry>,
    /// Lowercased gem name (without trailing " Support") → entry.
    pub gems: HashMap<String, ArtEntry>,
}

impl ArtIndex {
    /// Built-in snapshot embedded in the binary.
    pub fn builtin() -> Self {
        serde_json::from_str(BUILTIN_ART_JSON).expect("embedded item_art.json must be valid")
    }

    pub fn load_json(path: &Path) -> Result<Self, DataError> {
        Ok(serde_json::from_str(&fs::read_to_string(path)?)?)
    }

    pub fn save_json(&self, path: &Path) -> Result<(), DataError> {
        // Sorted, one-entry-per-line output keeps the committed snapshot diffable.
        fs::write(path, self.to_pretty_json()?)?;
        Ok(())
    }

    fn to_pretty_json(&self) -> Result<String, DataError> {
        fn section(
            out: &mut String,
            key: &str,
            map: &HashMap<String, ArtEntry>,
        ) -> Result<(), DataError> {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push_str(&format!("  {}: {{\n", serde_json::to_string(key)?));
            for (i, k) in keys.iter().enumerate() {
                let comma = if i + 1 == keys.len() { "" } else { "," };
                out.push_str(&format!(
                    "    {}: {}{}\n",
                    serde_json::to_string(k)?,
                    serde_json::to_string(&map[*k])?,
                    comma
                ));
            }
            out.push_str("  }");
            Ok(())
        }
        let mut out = String::from("{\n");
        out.push_str(&format!(
            "  \"version\": {},\n",
            serde_json::to_string(&self.version)?
        ));
        section(&mut out, "bases", &self.bases)?;
        out.push_str(",\n");
        section(&mut out, "uniques", &self.uniques)?;
        out.push_str(",\n");
        section(&mut out, "gems", &self.gems)?;
        out.push_str("\n}\n");
        Ok(out)
    }

    pub fn is_empty(&self) -> bool {
        self.bases.is_empty() && self.uniques.is_empty() && self.gems.is_empty()
    }

    /// Build an index from RePoE PoE2 `base_items.json`, `uniques.json` and `skill_gems.json`.
    pub fn from_repoe(
        base_items: &Value,
        uniques: &Value,
        skill_gems: &Value,
        version: impl Into<String>,
    ) -> Self {
        let mut index = ArtIndex {
            version: version.into(),
            ..Default::default()
        };

        // ---- Base items ----
        // Rank candidates so that name collisions resolve to real, current PoE2 equipment.
        let mut base_rank: HashMap<String, i32> = HashMap::new();
        if let Some(obj) = base_items.as_object() {
            for (id, v) in obj {
                if v.get("release_state").and_then(Value::as_str) != Some("released") {
                    continue;
                }
                let domain = v.get("domain").and_then(Value::as_str).unwrap_or("");
                let class = v.get("item_class").and_then(Value::as_str).unwrap_or("");
                if EXCLUDED_DOMAINS.contains(&domain) || EXCLUDED_CLASSES.contains(&class) {
                    continue;
                }
                let Some(name) = v.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let name = name.trim();
                if name.is_empty() || name.starts_with('[') {
                    continue; // "[DNT] ..." internal placeholders
                }
                let Some(art) = dds_to_art(
                    v.pointer("/visual_identity/dds_file")
                        .and_then(Value::as_str),
                ) else {
                    continue;
                };
                let rank = (domain == "item" || domain == "flask") as i32 * 2
                    + id.contains("/Four") as i32;
                let key = name.to_ascii_lowercase();
                if base_rank.get(&key).is_some_and(|&r| r >= rank) {
                    continue;
                }
                base_rank.insert(key.clone(), rank);
                index.bases.insert(
                    key,
                    ArtEntry {
                        name: name.to_string(),
                        class: class.to_string(),
                        art,
                        w: inv_dim(v, "inventory_width"),
                        h: inv_dim(v, "inventory_height"),
                    },
                );
            }
        }

        // ---- Uniques ----
        let unique_iter: Box<dyn Iterator<Item = &Value>> = match uniques {
            Value::Object(o) => Box::new(o.values()),
            Value::Array(a) => Box::new(a.iter()),
            _ => Box::new(std::iter::empty()),
        };
        for v in unique_iter {
            if v.get("is_alternate_art").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let Some(name) = v.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(art) = dds_to_art(
                v.pointer("/visual_identity/dds_file")
                    .and_then(Value::as_str),
            ) else {
                continue;
            };
            index
                .uniques
                .entry(name.trim().to_ascii_lowercase())
                .or_insert_with(|| ArtEntry {
                    name: name.trim().to_string(),
                    class: v
                        .get("item_class")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    art,
                    w: inv_dim(v, "inventory_width"),
                    h: inv_dim(v, "inventory_height"),
                });
        }

        // ---- Skill gems (icons) ----
        if let Some(obj) = skill_gems.as_object() {
            for v in obj.values() {
                if v.pointer("/base_item/release_state")
                    .and_then(Value::as_str)
                    == Some("unreleased")
                {
                    continue;
                }
                let Some(name) = v.pointer("/base_item/display_name").and_then(Value::as_str)
                else {
                    continue;
                };
                let Some(art) = dds_to_art(v.get("icon_dds_file").and_then(Value::as_str)) else {
                    continue;
                };
                if name.trim().starts_with('[') {
                    continue; // "[DNT-UNUSED] ..."
                }
                let gem_type = v.get("gem_type").and_then(Value::as_str).unwrap_or("");
                index.gems.entry(gem_key(name)).or_insert_with(|| ArtEntry {
                    name: name.trim().to_string(),
                    class: gem_type.to_string(),
                    art,
                    w: 1,
                    h: 1,
                });
            }
            // PoE2 supports are tiered ("Projectile Acceleration I/II/III"); add a tier-less
            // alias pointing at tier I so "Projectile Acceleration" also resolves.
            let aliases: Vec<(String, ArtEntry)> = index
                .gems
                .iter()
                .filter_map(|(k, e)| {
                    let base = k.strip_suffix(" i")?;
                    (!index.gems.contains_key(base)).then(|| (base.to_string(), e.clone()))
                })
                .collect();
            index.gems.extend(aliases);
        }

        index
    }

    /// Drop entries whose art isn't present in RePoE's `index.json` file listing.
    /// Returns the number of removed entries.
    pub fn retain_hosted(&mut self, repoe_index: &Value) -> usize {
        let mut hosted = std::collections::HashSet::new();
        collect_listing(repoe_index, "", &mut hosted);
        if hosted.is_empty() {
            return 0;
        }
        let before = self.bases.len() + self.uniques.len() + self.gems.len();
        let keep = |e: &ArtEntry| hosted.contains(&e.art);
        self.bases.retain(|_, e| keep(e));
        self.uniques.retain(|_, e| keep(e));
        self.gems.retain(|_, e| keep(e));
        before - (self.bases.len() + self.uniques.len() + self.gems.len())
    }

    /// Resolve an item's image (unique art, then base art, then fuzzy base match).
    pub fn resolve(&self, q: ItemArtQuery<'_>) -> Option<ArtRef> {
        let name = q.name.trim();
        let base = q.base_type.trim();
        let name_l = name.to_ascii_lowercase();
        let base_l = base.to_ascii_lowercase();

        if q.is_unique {
            if let Some(e) = self.uniques.get(&name_l) {
                return Some(to_ref(e, ArtSource::Unique));
            }
        }
        if !base_l.is_empty() {
            if let Some(e) = self.bases.get(&base_l) {
                return Some(to_ref(e, ArtSource::Base));
            }
        }
        if !name_l.is_empty() {
            if let Some(e) = self.bases.get(&name_l) {
                return Some(to_ref(e, ArtSource::Base));
            }
            // Unknown rarity (e.g. a bare name lookup) — still try uniques.
            if !q.is_unique {
                if let Some(e) = self.uniques.get(&name_l) {
                    return Some(to_ref(e, ArtSource::Unique));
                }
            }
        }
        for hay in [&base_l, &name_l] {
            if let Some(e) = self.longest_contained_base(hay) {
                return Some(to_ref(e, ArtSource::Base));
            }
        }
        None
    }

    /// Convenience: look up an item by a single free-text name (unique name or base type).
    pub fn resolve_name(&self, name: &str) -> Option<ArtRef> {
        let name_l = name.trim().to_ascii_lowercase();
        if let Some(e) = self.uniques.get(&name_l) {
            return Some(to_ref(e, ArtSource::Unique));
        }
        self.resolve(ItemArtQuery {
            name,
            base_type: name,
            is_unique: false,
        })
    }

    /// Skill / support gem icon by gem name ("Fireball", "Faster Projectiles", "... Support").
    pub fn gem_icon(&self, gem_name: &str) -> Option<ArtRef> {
        self.gems
            .get(&gem_key(gem_name))
            .map(|e| to_ref(e, ArtSource::Gem))
    }

    /// Case-insensitive substring search over uniques, bases and gems (for autocomplete).
    pub fn search(&self, query: &str, limit: usize) -> Vec<ArtRef> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u8, &ArtEntry, ArtSource)> = Vec::new();
        for (map, src) in [
            (&self.uniques, ArtSource::Unique),
            (&self.bases, ArtSource::Base),
            (&self.gems, ArtSource::Gem),
        ] {
            for (k, e) in map {
                let score = if *k == q {
                    0
                } else if k.starts_with(&q) {
                    1
                } else if k
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|w| w.starts_with(&q))
                {
                    2 // word prefix: "ring" → "Gold Ring"
                } else if k.contains(&q) {
                    3 // substring: "ring" → "Gathering Storm"
                } else {
                    continue;
                };
                hits.push((score, e, src));
            }
        }
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
        hits.into_iter()
            .take(limit)
            .map(|(_, e, s)| to_ref(e, s))
            .collect()
    }

    fn longest_contained_base(&self, hay: &str) -> Option<&ArtEntry> {
        if hay.len() < 4 {
            return None;
        }
        self.bases
            .iter()
            .filter(|(k, _)| k.len() >= 4 && contains_words(hay, k))
            .max_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| b.0.cmp(a.0)))
            .map(|(_, e)| e)
    }
}

fn to_ref(e: &ArtEntry, source: ArtSource) -> ArtRef {
    ArtRef {
        source,
        matched_name: e.name.clone(),
        art: e.art.clone(),
        width: e.w,
        height: e.h,
    }
}

fn gem_key(name: &str) -> String {
    let l = name.trim().to_ascii_lowercase();
    l.strip_suffix(" support").unwrap_or(&l).trim().to_string()
}

fn inv_dim(v: &Value, key: &str) -> u8 {
    v.get(key)
        .and_then(Value::as_u64)
        .map(|n| n.clamp(1, 8) as u8)
        .unwrap_or(1)
}

/// `Art/2DItems/Foo/Bar.dds` → `Art/2DItems/Foo/Bar`.
fn dds_to_art(dds: Option<&str>) -> Option<String> {
    let dds = dds?.trim();
    if dds.is_empty() {
        return None;
    }
    let stem = dds
        .rsplit_once('.')
        .filter(|(_, ext)| ext.eq_ignore_ascii_case("dds"))
        .map(|(s, _)| s)
        .unwrap_or(dds);
    is_safe_art_path(stem).then(|| stem.to_string())
}

/// True when `needle` appears in `hay` on word boundaries.
fn contains_words(hay: &str, needle: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = hay[start..].find(needle) {
        let i = start + pos;
        let j = i + needle.len();
        let before_ok = i == 0 || !hay.as_bytes()[i - 1].is_ascii_alphanumeric();
        let after_ok = j == hay.len() || !hay.as_bytes()[j].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
        start = i + 1;
        while !hay.is_char_boundary(start) {
            start += 1;
        }
    }
    false
}

fn collect_listing(node: &Value, prefix: &str, out: &mut std::collections::HashSet<String>) {
    match node {
        Value::Array(items) => {
            for it in items {
                collect_listing(it, prefix, out);
            }
        }
        Value::Object(o) => {
            let name = o.get("name").and_then(Value::as_str).unwrap_or("");
            let path = if name == "." || name.is_empty() {
                prefix.to_string()
            } else if prefix.is_empty() {
                name.to_string()
            } else {
                format!("{prefix}/{name}")
            };
            match o.get("type").and_then(Value::as_str) {
                Some("directory") => {
                    if let Some(c) = o.get("contents") {
                        collect_listing(c, &path, out);
                    }
                }
                Some("file") => {
                    if let Some(stem) = path.strip_suffix(".png") {
                        out.insert(stem.to_string());
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
}

/// Validates a relative art path (with or without extension) so it can be safely used
/// in URLs and on-disk cache paths: must start with `Art/`, contain only
/// `[A-Za-z0-9_ ./-]`, and never contain `..` or empty segments.
pub fn is_safe_art_path(p: &str) -> bool {
    p.starts_with("Art/")
        && p.len() < 300
        && p.split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/' | b' '))
}

/// Downloads item art from RePoE on demand and caches it on disk
/// (`<cache_dir>/Art/.../Foo.webp`). Used by `por-web`'s `/img/*` route and
/// `por images prefetch`.
#[derive(Debug, Clone)]
pub struct ImageCache {
    dir: PathBuf,
    upstream: String,
    client: reqwest::Client,
}

impl ImageCache {
    pub fn new(dir: impl Into<PathBuf>) -> Result<Self, DataError> {
        Self::with_upstream(dir, REPOE_POE2_BASE_URL)
    }

    pub fn with_upstream(dir: impl Into<PathBuf>, upstream: &str) -> Result<Self, DataError> {
        Ok(Self {
            dir: dir.into(),
            upstream: upstream.trim_end_matches('/').to_string(),
            client: reqwest::Client::builder()
                .user_agent("PoR/0.1 (Path of Rust item art cache)")
                .build()?,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Return image bytes for `rel_path` (e.g. `Art/2DItems/Rings/Ring1.webp`), fetching
    /// from upstream on a cache miss. Returns `Ok(None)` for invalid paths or upstream 404s.
    pub async fn get(&self, rel_path: &str) -> Result<Option<Vec<u8>>, DataError> {
        if !is_safe_art_path(rel_path) {
            return Ok(None);
        }
        let Some(ext) = rel_path.rsplit_once('.').map(|(_, e)| e) else {
            return Ok(None);
        };
        if ImageFormat::from_extension(ext).is_none() {
            return Ok(None);
        }
        let local = self.dir.join(rel_path);
        if let Ok(bytes) = tokio::fs::read(&local).await {
            return Ok(Some(bytes));
        }
        let url = format!("{}/{}", self.upstream, rel_path);
        let resp = self.client.get(&url).send().await?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let bytes = resp.error_for_status()?.bytes().await?.to_vec();
        if let Some(parent) = local.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        // Write to a temp file then rename, so concurrent readers never see partial files.
        let tmp = local.with_extension(format!("{ext}.part{}", std::process::id()));
        tokio::fs::write(&tmp, &bytes).await?;
        tokio::fs::rename(&tmp, &local).await?;
        Ok(Some(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ArtIndex {
        let bases = serde_json::json!({
            "Metadata/Items/Weapons/OneHandWeapons/OneHandMaces/FourOneHandMace1": {
                "domain": "item", "item_class": "One Hand Mace", "name": "Wooden Club",
                "release_state": "released", "inventory_width": 2, "inventory_height": 3,
                "visual_identity": {"dds_file": "Art/2DItems/Weapons/OneHandWeapons/OneHandMaces/Basetypes/1HMace01.dds"}
            },
            "Metadata/Items/Rings/FourRing1": {
                "domain": "item", "item_class": "Ring", "name": "Iron Ring",
                "release_state": "released", "inventory_width": 1, "inventory_height": 1,
                "visual_identity": {"dds_file": "Art/2DItems/Rings/Basetypes/IronRing.dds"}
            },
            "Metadata/Items/Hidden": {
                "domain": "undefined", "item_class": "HiddenItem", "name": "Hidden",
                "release_state": "released",
                "visual_identity": {"dds_file": "Art/2DItems/Effects/Hidden.dds"}
            },
            "Metadata/Items/Unreleased": {
                "domain": "item", "item_class": "Ring", "name": "Future Ring",
                "release_state": "unreleased",
                "visual_identity": {"dds_file": "Art/2DItems/Rings/Future.dds"}
            }
        });
        let uniques = serde_json::json!({
            "1": {"name": "Astramentis", "item_class": "Amulet", "is_alternate_art": false,
                  "inventory_width": 1, "inventory_height": 1,
                  "visual_identity": {"dds_file": "Art/2DItems/Amulets/Uniques/Astramentis.dds"}}
        });
        let gems = serde_json::json!({
            "Metadata/Items/Gem/SkillGemFireball": {
                "base_item": {"display_name": "Fireball", "release_state": "released"},
                "gem_type": "active", "icon_dds_file": "Art/2DArt/SkillIcons/Fireball.dds"
            },
            "Metadata/Items/Gems/SupportGemAccelerationTwo": {
                "base_item": {"display_name": "Projectile Acceleration II", "release_state": "released"},
                "gem_type": "support", "icon_dds_file": "Art/2DArt/SkillIcons/Support/4k/FasterProjectilesSupport.dds"
            },
            "Metadata/Items/Gems/SupportGemAcceleration": {
                "base_item": {"display_name": "Projectile Acceleration I", "release_state": "released"},
                "gem_type": "support", "icon_dds_file": "Art/2DArt/SkillIcons/Support/4k/FasterProjectilesSupport.dds"
            },
            "Metadata/Items/Gem/SupportGemFasterProjectiles": {
                "base_item": {"display_name": "Faster Projectiles", "release_state": "released"},
                "gem_type": "support", "icon_dds_file": "Art/2DArt/SkillIcons/FasterProj.dds"
            }
        });
        ArtIndex::from_repoe(&bases, &uniques, &gems, "test")
    }

    #[test]
    fn builds_index_and_filters_noise() {
        let idx = sample();
        assert!(idx.bases.contains_key("wooden club"));
        assert!(!idx.bases.contains_key("hidden"));
        assert!(!idx.bases.contains_key("future ring"));
        assert_eq!(idx.bases["wooden club"].w, 2);
        assert_eq!(idx.bases["wooden club"].h, 3);
    }

    #[test]
    fn resolves_unique_base_magic_and_gems() {
        let idx = sample();
        let u = idx
            .resolve(ItemArtQuery {
                name: "Astramentis",
                base_type: "Stellar Amulet",
                is_unique: true,
            })
            .unwrap();
        assert_eq!(u.source, ArtSource::Unique);
        assert_eq!(
            u.url(REPOE_POE2_BASE_URL, ImageFormat::Png),
            "https://repoe-fork.github.io/poe2/Art/2DItems/Amulets/Uniques/Astramentis.png"
        );

        let rare = idx
            .resolve(ItemArtQuery {
                name: "Doom Knuckle",
                base_type: "Iron Ring",
                is_unique: false,
            })
            .unwrap();
        assert_eq!(rare.matched_name, "Iron Ring");

        let magic = idx
            .resolve(ItemArtQuery {
                name: "",
                base_type: "Heavy Wooden Club of the Whale",
                is_unique: false,
            })
            .unwrap();
        assert_eq!(magic.matched_name, "Wooden Club");
        assert_eq!(
            magic.path(ImageFormat::Webp),
            "Art/2DItems/Weapons/OneHandWeapons/OneHandMaces/Basetypes/1HMace01.webp"
        );

        // Word-boundary matching: "Iron Ringmail" must not match "Iron Ring".
        assert!(
            idx.resolve(ItemArtQuery {
                name: "",
                base_type: "Iron Ringmail",
                is_unique: false
            })
            .is_none()
        );

        assert!(idx.gem_icon("Fireball").is_some());
        assert!(idx.gem_icon("Faster Projectiles Support").is_some());
        assert!(idx.gem_icon("Projectile Acceleration").is_some());
        assert!(idx.gem_icon("Projectile Acceleration II Support").is_some());
        assert_eq!(
            idx.resolve_name("astramentis").unwrap().source,
            ArtSource::Unique
        );
        assert_eq!(idx.search("club", 5).len(), 1);
        // Word-prefix hits rank above mid-word substring hits.
        assert_eq!(idx.search("ring", 5)[0].matched_name, "Iron Ring");
    }

    #[test]
    fn retain_hosted_drops_missing_art() {
        let mut idx = sample();
        let listing = serde_json::json!([{"type":"directory","name":".","contents":[
            {"type":"directory","name":"Art","contents":[
                {"type":"directory","name":"2DItems","contents":[
                    {"type":"directory","name":"Rings","contents":[
                        {"type":"directory","name":"Basetypes","contents":[
                            {"type":"file","name":"IronRing.png"}]}]}]}]}]}]);
        let removed = idx.retain_hosted(&listing);
        assert!(removed > 0);
        assert!(idx.bases.contains_key("iron ring"));
        assert!(!idx.bases.contains_key("wooden club"));
    }

    #[test]
    fn rejects_unsafe_paths() {
        assert!(is_safe_art_path("Art/2DItems/Rings/Ring1.webp"));
        assert!(!is_safe_art_path("Art/../etc/passwd"));
        assert!(!is_safe_art_path("/etc/passwd"));
        assert!(!is_safe_art_path("Art//x.png"));
        assert!(!is_safe_art_path("Art/x?.png"));
    }

    #[test]
    fn builtin_snapshot_loads() {
        let idx = ArtIndex::builtin();
        assert!(idx.bases.len() > 500, "bases: {}", idx.bases.len());
        assert!(idx.uniques.len() > 100);
        assert!(idx.gems.len() > 300);
    }
}
