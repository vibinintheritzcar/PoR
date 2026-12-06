use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::DataError;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WeaponBaseStats {
    pub physical_min: f64,
    pub physical_max: f64,
    pub crit_chance_base: f64,
    pub attack_rate_base: f64,
    pub range: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ArmourBaseStats {
    pub armour: f64,
    pub evasion: f64,
    pub energy_shield: f64,
    pub block_chance: f64,
    pub movement_penalty: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BaseItemRequirements {
    pub level: u32,
    pub str_req: u32,
    pub dex_req: u32,
    pub int_req: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BaseItem {
    pub name: String,
    pub item_type: String,
    pub tags: Vec<String>,
    pub implicit: Option<String>,
    pub spirit: f64,
    pub weapon: Option<WeaponBaseStats>,
    pub armour: Option<ArmourBaseStats>,
    pub req: BaseItemRequirements,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BaseItemDatabase {
    pub items: HashMap<String, BaseItem>,
}

impl BaseItemDatabase {
    pub fn find(&self, base_name: &str) -> Option<&BaseItem> {
        self.items.get(&base_name.trim().to_ascii_lowercase())
    }

    pub fn load_json(path: &Path) -> Result<Self, DataError> {
        let raw = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn save_json(&self, path: &Path) -> Result<(), DataError> {
        let raw = serde_json::to_string(self)?;
        fs::write(path, raw)?;
        Ok(())
    }

    /// Minimal built-in base items for offline tests before running `por compile-data`.
    pub fn builtin_poe2() -> Self {
        let mut db = Self::default();
        let entries = vec![
            BaseItem {
                name: "Dualstring Bow".into(),
                item_type: "Bow".into(),
                tags: vec!["bow".into(), "two_hand_weapon".into(), "weapon".into()],
                implicit: Some("Bow Attacks fire an additional Arrow".into()),
                weapon: Some(WeaponBaseStats {
                    physical_min: 22.0,
                    physical_max: 41.0,
                    crit_chance_base: 5.0,
                    attack_rate_base: 1.15,
                    range: 120.0,
                }),
                req: BaseItemRequirements {
                    level: 28,
                    dex_req: 65,
                    ..Default::default()
                },
                ..Default::default()
            },
            BaseItem {
                name: "Shortbow".into(),
                item_type: "Bow".into(),
                tags: vec!["bow".into(), "two_hand_weapon".into(), "weapon".into()],
                weapon: Some(WeaponBaseStats {
                    physical_min: 7.0,
                    physical_max: 14.0,
                    crit_chance_base: 5.0,
                    attack_rate_base: 1.25,
                    range: 120.0,
                }),
                ..Default::default()
            },
            BaseItem {
                name: "Rattling Sceptre".into(),
                item_type: "Sceptre".into(),
                tags: vec!["sceptre".into(), "one_hand_weapon".into(), "weapon".into()],
                spirit: 100.0,
                ..Default::default()
            },
        ];
        for e in entries {
            db.items.insert(e.name.to_ascii_lowercase(), e);
        }
        db
    }
}
