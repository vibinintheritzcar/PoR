use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::DataError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DamageType {
    Physical,
    Fire,
    Cold,
    Lightning,
    Chaos,
}

/// Exact per-level stats compiled from PoB2 `src/Data/Skills/*.lua`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillLevelData {
    pub level_requirement: u32,
    /// Attack weapon damage multiplier (e.g. `2.5` = 250% attack damage at level 20).
    pub base_multiplier: Option<f64>,
    /// Attack speed multiplier % (e.g. `-10.0` = 10% less attack speed -> 0.9x).
    pub attack_speed_multiplier: Option<f64>,
    pub crit_chance: Option<f64>,
    pub mana_cost: f64,
    pub spirit_reservation_flat: f64,
    /// Exact spell base min/max damage by damage type: `[Phys, Fire, Cold, Lightning, Chaos]`.
    pub spell_min: [f64; 5],
    pub spell_max: [f64; 5],
    /// Exact damage effectiveness override if present.
    pub damage_effectiveness: Option<f64>,
    /// Exact physical-to-elemental conversion % from level stats or constantStats.
    pub phys_to_fire: f64,
    pub phys_to_cold: f64,
    pub phys_to_lightning: f64,
    pub phys_to_chaos: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillDefinition {
    pub id: String,
    pub name: String,
    pub is_attack: bool,
    pub is_spell: bool,
    pub is_melee: bool,
    pub is_projectile: bool,
    pub is_area: bool,
    pub is_minion: bool,
    pub is_totem: bool,
    pub is_trigger: bool,
    pub is_aura_or_buff: bool,
    pub is_curse: bool,
    /// Fallback weapon damage multiplier or spell added damage effectiveness.
    pub damage_effectiveness: f64,
    pub base_cast_time: f64,
    pub base_crit_chance: f64,
    pub base_min_damage: f64,
    pub base_max_damage: f64,
    pub primary_damage_type: DamageType,
    /// Fallback flat Spirit reservation.
    pub spirit_reservation: f64,
    /// Optional % Mana reservation.
    pub mana_reservation_pct: f64,
    /// Conversion from Physical to primary element (0.0..=1.0).
    pub phys_conversion: f64,
    /// Extra skill mods granted by persistent buffs or skill constantStats.
    pub buff_mods: Vec<String>,
    /// Per-level exact scaling table compiled from PoB2 Lua data.
    #[serde(default)]
    pub levels: BTreeMap<u32, SkillLevelData>,
}

impl SkillDefinition {
    /// Look up the closest available level entry <= `level` (or the lowest level).
    pub fn level_data(&self, level: u32) -> Option<&SkillLevelData> {
        if self.levels.is_empty() {
            return None;
        }
        self.levels
            .range(..=level)
            .next_back()
            .map(|(_, v)| v)
            .or_else(|| self.levels.values().next())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupportDefinition {
    pub id: String,
    pub name: String,
    pub more_damage_pct: f64,
    pub more_attack_speed_pct: f64,
    pub more_cast_speed_pct: f64,
    pub more_crit_chance_pct: f64,
    pub more_crit_damage_pct: f64,
    pub more_elemental_damage_pct: f64,
    pub more_physical_damage_pct: f64,
    pub more_spell_damage_pct: f64,
    pub more_melee_damage_pct: f64,
    pub more_projectile_damage_pct: f64,
    pub more_area_damage_pct: f64,
    pub more_dot_damage_pct: f64,
    pub added_min: f64,
    pub added_max: f64,
    pub added_type: Option<DamageType>,
    pub spirit_reservation_flat: f64,
    pub spirit_cost_multiplier: f64,
    pub mana_cost_multiplier: f64,
}

impl Default for SupportDefinition {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            more_damage_pct: 0.0,
            more_attack_speed_pct: 0.0,
            more_cast_speed_pct: 0.0,
            more_crit_chance_pct: 0.0,
            more_crit_damage_pct: 0.0,
            more_elemental_damage_pct: 0.0,
            more_physical_damage_pct: 0.0,
            more_spell_damage_pct: 0.0,
            more_melee_damage_pct: 0.0,
            more_projectile_damage_pct: 0.0,
            more_area_damage_pct: 0.0,
            more_dot_damage_pct: 0.0,
            added_min: 0.0,
            added_max: 0.0,
            added_type: None,
            spirit_reservation_flat: 0.0,
            spirit_cost_multiplier: 1.0,
            mana_cost_multiplier: 1.0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillDatabase {
    /// Indexed by lowercased display name AND skillId for fast lookup.
    pub skills: HashMap<String, SkillDefinition>,
    pub supports: HashMap<String, SupportDefinition>,
    /// Secondary index: `skillId.to_ascii_lowercase()` -> `name.to_ascii_lowercase()`.
    #[serde(default)]
    pub skill_id_index: HashMap<String, String>,
    #[serde(default)]
    pub support_id_index: HashMap<String, String>,
}

impl SkillDatabase {
    pub fn find_skill(&self, name_or_id: &str) -> Option<&SkillDefinition> {
        let key = name_or_id.trim().to_ascii_lowercase();
        if let Some(s) = self.skills.get(&key) {
            return Some(s);
        }
        if let Some(mapped) = self.skill_id_index.get(&key) {
            return self.skills.get(mapped);
        }
        None
    }

    pub fn find_support(&self, name_or_id: &str) -> Option<&SupportDefinition> {
        let raw = name_or_id.trim().to_ascii_lowercase();
        if let Some(s) = self.supports.get(&raw) {
            return Some(s);
        }
        if let Some(mapped) = self.support_id_index.get(&raw) {
            if let Some(s) = self.supports.get(mapped) {
                return Some(s);
            }
        }
        let stripped = raw.trim_end_matches(" support").trim().to_string();
        if let Some(s) = self.supports.get(&stripped) {
            return Some(s);
        }
        // PoE2 tiered supports (e.g. "Martial Tempo I", "Martial Tempo II")
        for roman in [" i", " ii", " iii"] {
            if let Some(s) = self.supports.get(&format!("{stripped}{roman}")) {
                return Some(s);
            }
        }
        None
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

    /// Merge another SkillDatabase into this one (compiled PoB2 data takes precedence over fallback defaults,
    /// while preserving curated buff_mods when compiled entries lack them).
    pub fn merge_compiled(&mut self, compiled: SkillDatabase) {
        for (k, mut skill) in compiled.skills {
            if let Some(existing) = self.skills.get(&k) {
                if skill.buff_mods.is_empty() {
                    skill.buff_mods = existing.buff_mods.clone();
                }
            }
            if !skill.id.is_empty() {
                self.skill_id_index
                    .insert(skill.id.to_ascii_lowercase(), k.clone());
            }
            self.skills.insert(k, skill);
        }
        for (k, sup) in compiled.supports {
            if !sup.id.is_empty() {
                self.support_id_index
                    .insert(sup.id.to_ascii_lowercase(), k.clone());
            }
            self.supports.insert(k, sup);
        }
    }

    /// Merge RePoE PoE2 `gems.json` entries to broaden skill/support recognition.
    pub fn merge_repoe_gems(&mut self, path: &Path) -> Result<(), DataError> {
        let raw = fs::read_to_string(path)?;
        let root: Value = serde_json::from_str(&raw)?;
        if let Some(obj) = root.as_object() {
            for (id, entry) in obj {
                let display_name = entry
                    .get("base_item")
                    .and_then(|b| b.get("display_name"))
                    .and_then(|n| n.as_str());
                let Some(name) = display_name else { continue };
                // Legacy RePoE `gems.json` used `is_support`; PoE2 `skill_gems.json` uses
                // `gem_type: "active" | "support" | "spirit"`.
                let gem_type = entry.get("gem_type").and_then(|v| v.as_str()).unwrap_or("");
                let is_support = entry
                    .get("is_support")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(gem_type == "support");
                let key = name.trim_end_matches(" Support").to_ascii_lowercase();

                if is_support {
                    self.supports.entry(key).or_insert_with(|| SupportDefinition {
                        id: id.clone(),
                        name: name.to_string(),
                        more_damage_pct: 20.0,
                        ..Default::default()
                    });
                } else {
                    let mut tags: Vec<String> = entry
                        .get("active_skill")
                        .and_then(|a| a.get("types"))
                        .or_else(|| entry.get("tags"))
                        .and_then(|t| t.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| v.as_str().map(|s| s.to_ascii_lowercase()))
                                .collect()
                        })
                        .unwrap_or_default();
                    if gem_type == "spirit" {
                        tags.push("persistent".to_string());
                    }

                    let is_attack = tags.iter().any(|t| t.contains("attack"));
                    let is_spell = tags.iter().any(|t| t.contains("spell"));
                    let is_melee = tags.iter().any(|t| t.contains("melee"));
                    let is_projectile = tags.iter().any(|t| t.contains("projectile"));
                    let is_area = tags.iter().any(|t| t.contains("area"));
                    let is_minion = tags.iter().any(|t| t.contains("minion"));
                    let is_totem = tags.iter().any(|t| t.contains("totem"));
                    let is_trigger = tags.iter().any(|t| t.contains("trigger"));
                    let is_curse = tags.iter().any(|t| t.contains("curse"));
                    let is_aura_or_buff = tags
                        .iter()
                        .any(|t| t.contains("aura") || t.contains("buff") || t.contains("persistent"));
                    let cast_time = entry
                        .get("cast_time")
                        .and_then(|v| v.as_f64())
                        .map(|ms| if ms > 10.0 { ms / 1000.0 } else { ms })
                        .unwrap_or(0.8);

                    self.skills.entry(key).or_insert_with(|| SkillDefinition {
                        id: id.clone(),
                        name: name.to_string(),
                        is_attack,
                        is_spell: is_spell || !is_attack,
                        is_melee,
                        is_projectile,
                        is_area,
                        is_minion,
                        is_totem,
                        is_trigger,
                        is_aura_or_buff,
                        is_curse,
                        damage_effectiveness: if is_attack { 1.4 } else { 1.0 },
                        base_cast_time: cast_time.max(0.25),
                        base_crit_chance: 7.0,
                        base_min_damage: if is_attack { 0.0 } else { 180.0 },
                        base_max_damage: if is_attack { 0.0 } else { 320.0 },
                        primary_damage_type: DamageType::Physical,
                        spirit_reservation: if is_aura_or_buff { 30.0 } else { 0.0 },
                        mana_reservation_pct: 0.0,
                        phys_conversion: 0.0,
                        buff_mods: Vec::new(),
                        levels: BTreeMap::new(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Built-in PoE2 active skills, persistent Spirit buffs/heralds, and support gems.
    pub fn builtin_poe2() -> Self {
        let mut db = Self::default();

        let make_skill = |id: &str,
                          name: &str,
                          is_attack: bool,
                          is_spell: bool,
                          is_melee: bool,
                          is_projectile: bool,
                          is_aura_or_buff: bool,
                          damage_effectiveness: f64,
                          base_cast_time: f64,
                          base_crit_chance: f64,
                          base_min_damage: f64,
                          base_max_damage: f64,
                          primary_damage_type: DamageType,
                          spirit_reservation: f64,
                          phys_conversion: f64,
                          buff_mods: Vec<&str>| SkillDefinition {
            id: id.into(),
            name: name.into(),
            is_attack,
            is_spell,
            is_melee,
            is_projectile,
            is_area: false,
            is_minion: false,
            is_totem: false,
            is_trigger: false,
            is_aura_or_buff,
            is_curse: false,
            damage_effectiveness,
            base_cast_time,
            base_crit_chance,
            base_min_damage,
            base_max_damage,
            primary_damage_type,
            spirit_reservation,
            mana_reservation_pct: 0.0,
            phys_conversion,
            buff_mods: buff_mods.into_iter().map(str::to_string).collect(),
            levels: BTreeMap::new(),
        };

        let skills = vec![
            make_skill("LightningArrowPlayer", "Lightning Arrow", true, false, false, true, false, 1.55, 1.0, 5.0, 0.0, 0.0, DamageType::Lightning, 0.0, 0.40, vec![]),
            make_skill("IceShotPlayer", "Ice Shot", true, false, false, true, false, 1.48, 1.0, 5.0, 0.0, 0.0, DamageType::Cold, 0.0, 0.70, vec![]),
            make_skill("GasArrowPlayer", "Gas Arrow", true, false, false, true, false, 1.35, 1.0, 5.0, 0.0, 0.0, DamageType::Chaos, 0.0, 0.0, vec![]),
            make_skill("TempestFlurryPlayer", "Tempest Flurry", true, false, true, false, false, 1.25, 0.8, 10.0, 0.0, 0.0, DamageType::Lightning, 0.0, 0.60, vec![]),
            make_skill("IceStrikePlayer", "Ice Strike", true, false, true, false, false, 1.45, 0.85, 10.0, 0.0, 0.0, DamageType::Cold, 0.0, 0.80, vec![]),
            make_skill("HammerOfTheGodsPlayer", "Hammer of the Gods", true, false, true, false, false, 5.50, 1.8, 5.0, 0.0, 0.0, DamageType::Physical, 0.0, 0.0, vec![]),
            make_skill("ExplosiveShotPlayer", "Explosive Shot", true, false, false, true, false, 1.70, 1.0, 5.0, 0.0, 0.0, DamageType::Fire, 0.0, 0.70, vec![]),
            make_skill("SparkPlayer", "Spark", false, true, false, true, false, 1.0, 0.70, 9.0, 38.0, 720.0, DamageType::Lightning, 0.0, 0.0, vec![]),
            make_skill("ArcPlayer", "Arc", false, true, false, false, false, 1.2, 0.85, 9.0, 95.0, 880.0, DamageType::Lightning, 0.0, 0.0, vec![]),
            make_skill("CometPlayer", "Comet", false, true, false, false, false, 2.2, 1.40, 11.0, 620.0, 930.0, DamageType::Cold, 0.0, 0.0, vec![]),
            make_skill("FireballPlayer", "Fireball", false, true, false, true, false, 1.4, 0.85, 9.0, 340.0, 510.0, DamageType::Fire, 0.0, 0.0, vec![]),
            // Persistent Spirit Buffs / Heralds / Meta Gems
            make_skill("HeraldOfIcePlayer", "Herald of Ice", false, false, false, false, true, 0.0, 1.0, 0.0, 0.0, 0.0, DamageType::Cold, 30.0, 0.0, vec!["Adds 18 to 32 Cold Damage to Attacks"]),
            make_skill("HeraldOfThunderPlayer", "Herald of Thunder", false, false, false, false, true, 0.0, 1.0, 0.0, 0.0, 0.0, DamageType::Lightning, 30.0, 0.0, vec!["Adds 8 to 48 Lightning Damage to Attacks"]),
            make_skill("WindDancerPlayer", "Wind Dancer", false, false, false, false, true, 0.0, 1.0, 0.0, 0.0, 0.0, DamageType::Physical, 30.0, 0.0, vec!["40% more Evasion Rating"]),
            make_skill("GhostDancePlayer", "Ghost Dance", false, false, false, false, true, 0.0, 1.0, 0.0, 0.0, 0.0, DamageType::Physical, 30.0, 0.0, vec![]),
            make_skill("GrimFeastPlayer", "Grim Feast", false, false, false, false, true, 0.0, 1.0, 0.0, 0.0, 0.0, DamageType::Chaos, 30.0, 0.0, vec![]),
            make_skill("ArchmagePlayer", "Archmage", false, false, false, false, true, 0.0, 1.0, 0.0, 0.0, 0.0, DamageType::Lightning, 100.0, 0.0, vec!["Gain 8% of Damage as Extra Lightning Damage per 100 maximum Mana"]),
            make_skill("CombatFrenzyPlayer", "Combat Frenzy", false, false, false, false, true, 0.0, 1.0, 0.0, 0.0, 0.0, DamageType::Cold, 30.0, 0.0, vec![]),
            make_skill("CastOnFreezePlayer", "Cast on Freeze", false, false, false, false, true, 0.0, 1.0, 0.0, 0.0, 0.0, DamageType::Cold, 60.0, 0.0, vec![]),
            make_skill("CastOnCriticalPlayer", "Cast on Critical", false, false, false, false, true, 0.0, 1.0, 0.0, 0.0, 0.0, DamageType::Lightning, 100.0, 0.0, vec![]),
            make_skill("BlinkPlayer", "Blink", false, false, false, false, true, 0.0, 1.0, 0.0, 0.0, 0.0, DamageType::Physical, 60.0, 0.0, vec![]),
        ];

        for s in skills {
            let key = s.name.to_ascii_lowercase();
            db.skill_id_index.insert(s.id.to_ascii_lowercase(), key.clone());
            db.skills.insert(key, s);
        }

        let supports = vec![
            SupportDefinition { id: "SupportMartialTempo".into(), name: "Martial Tempo".into(), more_attack_speed_pct: 25.0, ..Default::default() },
            SupportDefinition { id: "SupportArcaneTempo".into(), name: "Arcane Tempo".into(), more_cast_speed_pct: 25.0, ..Default::default() },
            SupportDefinition { id: "SupportPrimalArmament".into(), name: "Primal Armament".into(), more_elemental_damage_pct: 25.0, ..Default::default() },
            SupportDefinition { id: "SupportLightningInfusion".into(), name: "Lightning Infusion".into(), more_elemental_damage_pct: 25.0, ..Default::default() },
            SupportDefinition { id: "SupportColdInfusion".into(), name: "Cold Infusion".into(), more_elemental_damage_pct: 25.0, ..Default::default() },
            SupportDefinition { id: "SupportFireInfusion".into(), name: "Fire Infusion".into(), more_elemental_damage_pct: 25.0, ..Default::default() },
            SupportDefinition { id: "SupportConcentratedEffect".into(), name: "Concentrated Effect".into(), more_area_damage_pct: 40.0, ..Default::default() },
            SupportDefinition { id: "SupportControlledDestruction".into(), name: "Controlled Destruction".into(), more_spell_damage_pct: 30.0, ..Default::default() },
            SupportDefinition { id: "SupportBrutality".into(), name: "Brutality".into(), more_physical_damage_pct: 35.0, ..Default::default() },
            SupportDefinition { id: "SupportHeft".into(), name: "Heft".into(), more_physical_damage_pct: 20.0, ..Default::default() },
            SupportDefinition { id: "SupportCloseCombat".into(), name: "Close Combat".into(), more_melee_damage_pct: 25.0, ..Default::default() },
            SupportDefinition { id: "SupportSupercritical".into(), name: "Supercritical".into(), more_crit_damage_pct: 40.0, more_crit_chance_pct: -20.0, ..Default::default() },
            SupportDefinition { id: "SupportInevitableCritical".into(), name: "Inevitable Critical".into(), more_crit_chance_pct: 35.0, ..Default::default() },
            SupportDefinition { id: "SupportClarity".into(), name: "Clarity".into(), spirit_reservation_flat: 10.0, ..Default::default() },
            SupportDefinition { id: "SupportVitality".into(), name: "Vitality".into(), spirit_reservation_flat: 20.0, ..Default::default() },
            SupportDefinition { id: "SupportHerbalism".into(), name: "Herbalism".into(), spirit_reservation_flat: 15.0, ..Default::default() },
            SupportDefinition { id: "SupportCannibalism".into(), name: "Cannibalism".into(), spirit_reservation_flat: 15.0, ..Default::default() },
            SupportDefinition { id: "SupportPrecision".into(), name: "Precision".into(), spirit_reservation_flat: 10.0, ..Default::default() },
        ];

        for sup in supports {
            let key = sup.name.to_ascii_lowercase();
            db.support_id_index.insert(sup.id.to_ascii_lowercase(), key.clone());
            db.supports.insert(key, sup);
        }

        db
    }
}
