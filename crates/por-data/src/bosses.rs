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
