use por_data::{BossPreset, GameData};
use por_pob::{BuildDocument, ConfigValue};
use serde::{Deserialize, Serialize};

use crate::defence::{DefenceSummary, compute_defences};
use crate::mod_db::{CalcContext, ModDB};
use crate::mod_parser::parse_mod_line;
use crate::offence::{OffenceSummary, compute_offence};
use crate::tree_solver::{TreeAnalysis, analyze_tree};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleDiff {
    pub stat_name: String,
    pub engine_value: f64,
    pub pob_xml_value: f64,
    pub delta_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildReport {
    pub class_name: String,
    pub ascendancy_name: String,
    pub level: u32,
    pub enemy_preset: BossPreset,
    pub tree: TreeAnalysis,
    pub defence: DefenceSummary,
    pub offence: OffenceSummary,
    /// Parity comparison against `<PlayerStat>` values embedded in the PoB2 XML (if present).
    pub oracle_diffs: Vec<OracleDiff>,
}

/// Pure-Rust PoE2 build calculation engine.
pub struct BuildEngine<'a> {
    data: &'a GameData,
}

impl<'a> BuildEngine<'a> {
    pub fn new(data: &'a GameData) -> Self {
        Self { data }
    }

    /// Evaluate a [`BuildDocument`] completely in memory and produce a [`BuildReport`].
    pub fn evaluate(&self, doc: &BuildDocument) -> BuildReport {
        let mut db = ModDB::new();
        let mut ctx = build_config_context(doc);

        // 1. Passive Tree nodes (including Weapon Set 1 passives) + socketed jewels
        let tree_analysis = if let Some(spec) = doc.active_tree_spec() {
            let all_active_nodes = spec
                .nodes
                .iter()
                .chain(spec.weapon_set_1_nodes.iter())
                .copied();
            for node_id in all_active_nodes {
                if let Some(node) = self.data.tree.nodes.get(&node_id) {
                    apply_keystone_flags(&node.name, &mut db);
                    for stat_line in &node.stats {
                        db.add_all(parse_mod_line(stat_line, &format!("Tree:{}", node.name)));
                    }
                }
            }
            // Socketed jewels
            for (&node_id, &item_id) in &spec.sockets {
                if let Some(entry) = doc.items.items.get(&item_id) {
                    let src = format!("Jewel@{node_id}");
                    for m in &entry.parsed.mods {
                        db.add_all(parse_mod_line(&m.text, &src));
                    }
                }
            }
            analyze_tree(&self.data.tree, spec, &doc.build.class_name)
        } else {
            TreeAnalysis::default()
        };

        // Campaign quest rewards (PoB2 Config tab: fixed rewards default on).
        db.add_all(crate::quests::quest_reward_mods(doc.active_config()));

        // 2. Equipped Items (local armour/evasion/ES/block/spirit + base fallback + all mod lines)
        for (slot, &item_id) in doc.active_slots() {
            if slot.contains("Swap") {
                continue;
            }
            let Some(entry) = doc.items.items.get(&item_id) else {
                continue;
            };
            let item = &entry.parsed;
            let src = format!("Item:{slot}");
            let base = self.data.bases.find(&item.base_type);

            if let Some(armour) = item
                .armour
                .or_else(|| base.and_then(|b| b.armour.as_ref()).map(|a| a.armour).filter(|&v| v > 0.0))
            {
                db.add_base("Armour", armour, &src);
            }
            if let Some(evasion) = item
                .evasion
                .or_else(|| base.and_then(|b| b.armour.as_ref()).map(|a| a.evasion).filter(|&v| v > 0.0))
            {
                db.add_base("Evasion", evasion, &src);
            }
            if let Some(es) = item
                .energy_shield
                .or_else(|| base.and_then(|b| b.armour.as_ref()).map(|a| a.energy_shield).filter(|&v| v > 0.0))
            {
                db.add_base("EnergyShield", es, &src);
            }
            if let Some(block) = item
                .block_chance
                .or_else(|| base.and_then(|b| b.armour.as_ref()).map(|a| a.block_chance).filter(|&v| v > 0.0))
            {
                db.add_base("BlockChance", block, &src);
            }
            if let Some(spirit) = item
                .spirit
                .or_else(|| base.map(|b| b.spirit).filter(|&v| v > 0.0))
            {
                db.add_base("Spirit", spirit, &src);
            }

            // PoE2 Charm immunities
            if slot.starts_with("Charm") {
                let lc = item.base_type.to_ascii_lowercase();
                if lc.contains("thawing") {
                    db.add_flag("FreezeImmune", &src);
                }
                if lc.contains("staunching") {
                    db.add_flag("BleedImmune", &src);
                    db.add_flag("CorruptedBloodImmune", &src);
                }
                if lc.contains("stone") {
                    db.add_flag("StunImmune", &src);
                }
                if lc.contains("grounding") {
                    db.add_flag("ShockImmune", &src);
                }
                if lc.contains("dousing") {
                    db.add_flag("IgniteImmune", &src);
                }
            }

            let is_weapon_slot = slot == "Weapon 1" || slot == "Weapon 2";
            for mod_line in &item.mods {
                if is_weapon_slot
                    && is_local_weapon_stat(&mod_line.text)
                    && item.physical_damage.is_some()
                {
                    continue;
                }
                db.add_all(parse_mod_line(&mod_line.text, &src));
            }
        }

        // 3. Persistent Spirit Buffs / Heralds / Auras
        for group in doc.active_skills() {
            if !group.enabled {
                continue;
            }
            for gem in &group.gems {
                if !gem.enabled || gem.is_support {
                    continue;
                }
                let skill = self
                    .data
                    .skills
                    .find_skill(&gem.name_spec)
                    .or_else(|| self.data.skills.find_skill(&gem.skill_id));
                if let Some(skill) = skill {
                    if skill.is_aura_or_buff {
                        for buff_mod in &skill.buff_mods {
                            db.add_all(parse_mod_line(buff_mod, &format!("Buff:{}", skill.name)));
                        }
                    }
                }
            }
        }

        // 4. Resolve Charges from `<Config>` (default max = 3 + bonus)
        apply_charge_multipliers(doc, &db, &mut ctx);

        // 5. Determine enemy preset from `<Config>`
        let enemy_preset = doc
            .active_config()
            .get("enemyIsBoss")
            .and_then(|v| match v {
                ConfigValue::String(s) => Some(BossPreset::from_config_str(s)),
                _ => None,
            })
            .unwrap_or(BossPreset::Pinnacle);
        let mut enemy = enemy_preset.profile();
        // Enemy level & accuracy exactly as PoB2 derives them (monsterAccuracyTable).
        let configured_level = match doc.active_config().get("enemyLevel") {
            Some(ConfigValue::Number(n)) if *n > 0.0 => Some(*n as u32),
            Some(ConfigValue::String(s)) => s.trim().parse::<u32>().ok(),
            _ => None,
        };
        enemy.level = enemy_preset.pob_enemy_level(doc.build.level, configured_level);
        enemy.enemy_accuracy = por_data::monster_accuracy(enemy.level);

        // 6. Calculate Defences (populates Str/Dex/Int/Life/Mana/ES/Spirit into `ctx`!)
        let defence = compute_defences(doc, self.data, &db, &mut ctx, &enemy);

        // 7. Calculate Offence (uses populated `ctx` for PerStat like Archmage / HoWA!)
        let offence = compute_offence(doc, self.data, &db, &ctx, defence.dexterity, &enemy);

        // 8. Compare against PoB XML `<PlayerStat>` oracle when present
        let oracle_diffs = compute_oracle_diffs(doc, &defence, &offence);

        BuildReport {
            class_name: doc.build.class_name.clone(),
            ascendancy_name: doc.build.ascendancy_name.clone(),
            level: doc.build.level,
            enemy_preset,
            tree: tree_analysis,
            defence,
            offence,
            oracle_diffs,
        }
    }
}

fn build_config_context(doc: &BuildDocument) -> CalcContext {
    let mut ctx = CalcContext::default();
    let cfg = doc.active_config();

    let bool_cfg = |key: &str| matches!(cfg.get(key), Some(ConfigValue::Bool(true)));
    let num_cfg = |key: &str| match cfg.get(key) {
        Some(ConfigValue::Number(n)) => Some(*n),
        _ => None,
    };

    ctx.set_condition("FullLife", bool_cfg("conditionFullLife"));
    ctx.set_condition("LowLife", bool_cfg("conditionLowLife"));
    ctx.set_condition("CritRecently", bool_cfg("conditionCritRecently"));
    ctx.set_condition("KilledRecently", bool_cfg("conditionKilledRecently"));
    ctx.set_condition("EnemyShocked", bool_cfg("conditionEnemyShocked"));
    ctx.set_condition("FireExposure", bool_cfg("conditionEnemyFireExposure"));
    ctx.set_condition("ColdExposure", bool_cfg("conditionEnemyColdExposure"));
    ctx.set_condition("LightningExposure", bool_cfg("conditionEnemyLightningExposure"));

    if let Some(rage) = num_cfg("multiplierRage") {
        ctx.set_multiplier("Rage", rage);
    } else if bool_cfg("useRage") {
        ctx.set_multiplier("Rage", 30.0);
    }
    if let Some(withered) = num_cfg("multiplierWitheredStackCount") {
        ctx.set_multiplier("WitheredStack", withered);
    }

    ctx
}

fn apply_charge_multipliers(doc: &BuildDocument, db: &ModDB, ctx: &mut CalcContext) {
    let cfg = doc.active_config();
    for (cfg_bool, cfg_num, max_key, mult_key) in [
        ("usePowerCharges", "overridePowerCharges", "PowerChargesMax", "PowerCharge"),
        ("useFrenzyCharges", "overrideFrenzyCharges", "FrenzyChargesMax", "FrenzyCharge"),
        ("useEnduranceCharges", "overrideEnduranceCharges", "EnduranceChargesMax", "EnduranceCharge"),
    ] {
        if matches!(cfg.get(cfg_bool), Some(ConfigValue::Bool(true))) {
            let max_c = 3.0 + db.sum_base(&[max_key]);
            let count = match cfg.get(cfg_num) {
                Some(ConfigValue::Number(n)) => *n,
                _ => max_c,
            };
            ctx.set_multiplier(mult_key, count.max(0.0));
        }
    }
}

fn apply_keystone_flags(name: &str, db: &mut ModDB) {
    match name.to_ascii_lowercase().as_str() {
        "acrobatics" => db.add_flag("Acrobatics", "Tree:Acrobatics"),
        "chaos inoculation" => {
            db.add_override("Life", 1.0, "Tree:Chaos Inoculation");
            db.add_flag("ChaosInoculation", "Tree:Chaos Inoculation");
        }
        "mind over matter" => {
            db.add_flag("MindOverMatter", "Tree:Mind Over Matter");
            db.add_base("DamageTakenFromManaBeforeLife", 100.0, "Tree:Mind Over Matter");
        }
        "eldritch battery" => db.add_flag("EldritchBattery", "Tree:Eldritch Battery"),
        "iron reflexes" => db.add_flag("IronReflexes", "Tree:Iron Reflexes"),
        "blood magic" => db.add_flag("BloodMagic", "Tree:Blood Magic"),
        "zealot's oath" => db.add_flag("ZealotsOath", "Tree:Zealot's Oath"),
        "resolute technique" => {
            db.add_flag("CannotBeEvaded", "Tree:Resolute Technique");
            db.add_flag("NeverCrit", "Tree:Resolute Technique");
        }
        "avatar of fire" => db.add_flag("AvatarOfFire", "Tree:Avatar of Fire"),
        _ => {}
    }
}

fn is_local_weapon_stat(text: &str) -> bool {
    let lc = text.to_ascii_lowercase();
    lc.contains("increased physical damage")
        || lc.contains("increased attack speed")
        || lc.contains("to critical hit chance")
        || lc.starts_with("adds ") && !lc.contains("to attacks") && !lc.contains("to spells")
}

fn compute_oracle_diffs(
    doc: &BuildDocument,
    defence: &DefenceSummary,
    offence: &OffenceSummary,
) -> Vec<OracleDiff> {
    let checks: &[(&str, f64)] = &[
        ("Life", defence.life),
        ("EnergyShield", defence.energy_shield),
        ("Mana", defence.mana),
        ("Spirit", defence.spirit_total),
        ("Armour", defence.armour),
        ("Evasion", defence.evasion),
        ("FireResist", defence.resists.fire),
        ("ColdResist", defence.resists.cold),
        ("LightningResist", defence.resists.lightning),
        ("ChaosResist", defence.resists.chaos),
        ("TotalEHP", defence.total_ehp),
        ("CombinedDPS", offence.combined_pinnacle_dps),
        ("FullDPS", offence.full_dps),
    ];

    let mut diffs = Vec::new();
    for &(stat, eng_val) in checks {
        if let Some(&pob_val) = doc.build.player_stats.get(stat) {
            let delta_pct = if pob_val.abs() > 1e-6 {
                ((eng_val - pob_val) / pob_val) * 100.0
            } else {
                0.0
            };
            diffs.push(OracleDiff {
                stat_name: stat.to_string(),
                engine_value: eng_val,
                pob_xml_value: pob_val,
                delta_pct: (delta_pct * 10.0).round() / 10.0,
            });
        }
    }
    diffs
}
