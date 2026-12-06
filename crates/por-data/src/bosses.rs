use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BossPreset {
    Standard,
    MapBoss,
    Pinnacle,
    UberPinnacle,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnemyProfile {
    pub preset: BossPreset,
    pub level: u32,
    pub fire_resist: f64,
    pub cold_resist: f64,
    pub lightning_resist: f64,
    pub chaos_resist: f64,
    pub armour: f64,
    pub evasion: f64,
    /// Incoming base hit damage used for EHP & Armour mitigation estimates.
    pub hit_damage_phys: f64,
    pub hit_damage_ele: f64,
    pub hit_damage_chaos: f64,
    /// Preset fallback only: `BuildEngine` replaces this (and `level`) with PoB2's
    /// `monsterAccuracyTable` value for the enemy level (see `BossPreset::pob_enemy_level`).
    pub enemy_accuracy: f64,
}

impl BossPreset {
    pub fn from_config_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "uber" | "uberpinnacle" | "uber pinnacle" => Self::UberPinnacle,
            "pinnacle" | "guardian" | "shaper" => Self::Pinnacle,
            "boss" | "mapboss" | "standardboss" => Self::MapBoss,
            _ => Self::Standard,
        }
    }

    pub fn profile(self) -> EnemyProfile {
        match self {
            BossPreset::Standard => EnemyProfile {
                preset: self,
                level: 82,
                fire_resist: 0.0,
                cold_resist: 0.0,
                lightning_resist: 0.0,
                chaos_resist: 0.0,
                armour: 500.0,
                evasion: 600.0,
                hit_damage_phys: 1800.0,
                hit_damage_ele: 1800.0,
                hit_damage_chaos: 1200.0,
                enemy_accuracy: 1100.0,
            },
            BossPreset::MapBoss => EnemyProfile {
                preset: self,
                level: 82,
                fire_resist: 40.0,
                cold_resist: 40.0,
                lightning_resist: 40.0,
                chaos_resist: 20.0,
                armour: 2500.0,
                evasion: 1000.0,
                hit_damage_phys: 2800.0,
                hit_damage_ele: 3200.0,
                hit_damage_chaos: 1800.0,
                enemy_accuracy: 1450.0,
            },
            BossPreset::Pinnacle => EnemyProfile {
                preset: self,
                level: 82,
                fire_resist: 50.0,
                cold_resist: 50.0,
                lightning_resist: 50.0,
                chaos_resist: 30.0,
                armour: 5000.0,
                evasion: 1400.0,
                hit_damage_phys: 3500.0,
                hit_damage_ele: 4200.0,
                hit_damage_chaos: 2400.0,
                enemy_accuracy: 1750.0,
            },
            BossPreset::UberPinnacle => EnemyProfile {
                preset: self,
                level: 84,
                fire_resist: 75.0,
                cold_resist: 75.0,
                lightning_resist: 75.0,
                chaos_resist: 40.0,
                armour: 8000.0,
                evasion: 1800.0,
                hit_damage_phys: 4800.0,
                hit_damage_ele: 5500.0,
                hit_damage_chaos: 3200.0,
                enemy_accuracy: 2100.0,
            },
        }
    }
}

/// Highest enemy level PoB2 allows (`data.misc.MaxEnemyLevel`).
pub const MAX_ENEMY_LEVEL: u32 = 85;

/// Default enemy level for Pinnacle and Uber bosses in PoB2's Config tab.
pub const PINNACLE_ENEMY_LEVEL: u32 = 82;

/// Monster accuracy by level 1..=100 (PoB2 `Data/Misc.lua` `monsterAccuracyTable`).
pub const MONSTER_ACCURACY_TABLE: [f64; 100] = [
    32.0, 35.0, 39.0, 43.0, 48.0, 52.0, 57.0, 62.0, 67.0, 72.0,
    78.0, 84.0, 90.0, 96.0, 103.0, 110.0, 117.0, 124.0, 132.0, 140.0,
    149.0, 158.0, 167.0, 176.0, 186.0, 196.0, 207.0, 218.0, 230.0, 242.0,
    254.0, 267.0, 281.0, 295.0, 309.0, 325.0, 340.0, 356.0, 373.0, 391.0,
    409.0, 428.0, 447.0, 468.0, 489.0, 511.0, 533.0, 557.0, 581.0, 606.0,
    632.0, 659.0, 688.0, 717.0, 747.0, 778.0, 810.0, 844.0, 878.0, 914.0,
    951.0, 990.0, 1030.0, 1071.0, 1114.0, 1158.0, 1204.0, 1251.0, 1300.0, 1351.0,
    1403.0, 1457.0, 1514.0, 1572.0, 1632.0, 1694.0, 1758.0, 1824.0, 1893.0, 1964.0,
    2038.0, 2114.0, 2192.0, 2273.0, 2357.0, 2444.0, 2534.0, 2626.0, 2722.0, 2821.0,
    2923.0, 3029.0, 3138.0, 3251.0, 3368.0, 3488.0, 3613.0, 3741.0, 3874.0, 4011.0,
];

/// Monster accuracy at `level` (clamped to 1..=100).
pub fn monster_accuracy(level: u32) -> f64 {
    MONSTER_ACCURACY_TABLE[(level.clamp(1, 100) - 1) as usize]
}

impl BossPreset {
    /// Enemy level the way PoB2 picks it (`ConfigTab:UpdateLevel`): the Config tab's
    /// "Enemy Level" if set, else 82 for Pinnacle/Uber bosses and the character level
    /// otherwise; always capped at 85.
    pub fn pob_enemy_level(self, character_level: u32, configured: Option<u32>) -> u32 {
        let level = match configured.filter(|&l| l > 0) {
            Some(l) => l,
            None => match self {
                BossPreset::Pinnacle | BossPreset::UberPinnacle => PINNACLE_ENEMY_LEVEL,
                _ => character_level.max(1),
            },
        };
        level.min(MAX_ENEMY_LEVEL)
    }
}

#[cfg(test)]
mod pob_enemy_tests {
    use super::*;

    #[test]
    fn enemy_level_and_accuracy_follow_pob2() {
        assert_eq!(BossPreset::Pinnacle.pob_enemy_level(95, None), 82);
        assert_eq!(BossPreset::Pinnacle.pob_enemy_level(40, Some(70)), 70);
        assert_eq!(BossPreset::Standard.pob_enemy_level(40, None), 40);
        assert_eq!(BossPreset::Standard.pob_enemy_level(99, None), 85);
        assert_eq!(monster_accuracy(1), 32.0);
        assert_eq!(monster_accuracy(82), 2114.0);
        assert_eq!(monster_accuracy(100), 4011.0);
    }
}
