pub mod art;
pub mod bases;
pub mod bosses;
pub mod compiler;
pub mod lua_table;
pub mod skills;
pub mod sync;
pub mod tree;

use std::path::Path;
use thiserror::Error;

pub use art::{
    ArtEntry, ArtIndex, ArtRef, ArtSource, ImageCache, ImageFormat, ItemArtQuery,
    REPOE_POE2_BASE_URL,
};
pub use bases::{ArmourBaseStats, BaseItem, BaseItemDatabase, BaseItemRequirements, WeaponBaseStats};
pub use bosses::{
    BossPreset, EnemyProfile, MAX_ENEMY_LEVEL, MONSTER_ACCURACY_TABLE, PINNACLE_ENEMY_LEVEL,
    monster_accuracy,
};
pub use compiler::{CompileReport, compile_pob2_upstream};
pub use skills::{DamageType, SkillDatabase, SkillDefinition, SkillLevelData, SupportDefinition};
pub use sync::{SyncConfig, SyncReport, build_art_index, sync_upstream_data};
pub use tree::{ClassInfo, PassiveNode, PassiveTree};

#[derive(Debug, Error)]
pub enum DataError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
}

/// Complete PoE2 game dataset used by `por-engine`.
#[derive(Debug, Clone)]
pub struct GameData {
    pub tree: PassiveTree,
    pub skills: SkillDatabase,
    pub bases: BaseItemDatabase,
    /// Item / unique / gem image index (RePoE).
    pub art: ArtIndex,
}

impl GameData {
    /// Load from a synced/compiled `data_cache` directory if present, falling back to built-in PoE2 data.
    pub fn load_or_builtin(cache_dir: &Path) -> Self {
        let tree_path = cache_dir.join("tree.json");
        let tree = if tree_path.exists() {
            match PassiveTree::load_pob2_json(&tree_path) {
                Ok(t) => {
                    tracing::info!(nodes = t.nodes.len(), "Loaded synced PoB2 passive tree");
                    t
                }
                Err(err) => {
                    tracing::warn!(%err, "Failed to load synced tree.json; falling back to built-in tree");
                    PassiveTree::builtin_poe2()
                }
            }
        } else {
            PassiveTree::builtin_poe2()
        };

        let mut skills = SkillDatabase::builtin_poe2();
        let compiled_skills = cache_dir.join("compiled_skills.json");
        if compiled_skills.exists() {
            match SkillDatabase::load_json(&compiled_skills) {
                Ok(cs) => {
                    tracing::info!(
                        active = cs.skills.len(),
                        supports = cs.supports.len(),
                        "Loaded compiled PoB2 skills"
                    );
                    skills.merge_compiled(cs);
                }
                Err(err) => {
                    tracing::warn!(%err, "Failed to load compiled_skills.json");
                }
            }
        }
        let repoe_gems = cache_dir.join("repoe_gems.json");
        if repoe_gems.exists() {
            if let Err(err) = skills.merge_repoe_gems(&repoe_gems) {
                tracing::warn!(%err, "Failed to merge RePoE gems.json");
            }
        }

        let compiled_bases = cache_dir.join("compiled_bases.json");
        let bases = if compiled_bases.exists() {
            match BaseItemDatabase::load_json(&compiled_bases) {
                Ok(b) => {
                    tracing::info!(bases = b.items.len(), "Loaded compiled PoB2 base items");
                    b
                }
                Err(err) => {
                    tracing::warn!(%err, "Failed to load compiled_bases.json; using built-in bases");
                    BaseItemDatabase::builtin_poe2()
                }
            }
        } else {
            BaseItemDatabase::builtin_poe2()
        };

        let art_path = cache_dir.join("item_art.json");
        let art = match art_path.exists().then(|| ArtIndex::load_json(&art_path)) {
            Some(Ok(a)) if !a.is_empty() => {
                tracing::info!(
                    bases = a.bases.len(),
                    uniques = a.uniques.len(),
                    gems = a.gems.len(),
                    version = %a.version,
                    "Loaded synced RePoE item art index"
                );
                a
            }
            Some(Err(err)) => {
                tracing::warn!(%err, "Failed to load item_art.json; using built-in item art snapshot");
                ArtIndex::builtin()
            }
            _ => ArtIndex::builtin(),
        };

        Self {
            tree,
            skills,
            bases,
            art,
        }
    }

    /// Built-in offline PoE2 dataset (fast, zero external files required).
    pub fn builtin() -> Self {
        Self {
            tree: PassiveTree::builtin_poe2(),
            skills: SkillDatabase::builtin_poe2(),
            bases: BaseItemDatabase::builtin_poe2(),
            art: ArtIndex::builtin(),
        }
    }
}
