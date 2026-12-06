use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use crate::DataError;
use crate::bases::{ArmourBaseStats, BaseItem, BaseItemDatabase, BaseItemRequirements, WeaponBaseStats};
use crate::lua_table::{LuaValue, parse_pob2_lua_file};
use crate::skills::{DamageType, SkillDatabase, SkillDefinition, SkillLevelData, SupportDefinition};

#[derive(Debug, Clone)]
pub struct CompileReport {
    pub active_skills_compiled: usize,
    pub support_gems_compiled: usize,
    pub base_items_compiled: usize,
}

/// Compile all PoB2 Lua data files from a local `PathOfBuilding-PoE2` checkout (`pob2_root/src/Data/`)
/// into fast JSON snapshots in `out_dir`.
pub fn compile_pob2_upstream(
    pob2_root: &Path,
    out_dir: &Path,
) -> Result<CompileReport, DataError> {
    fs::create_dir_all(out_dir)?;

    let data_dir = pob2_root.join("src").join("Data");
    let skills_db = compile_skills_dir(&data_dir.join("Skills"))?;
    let bases_db = compile_bases_dir(&data_dir.join("Bases"))?;

    let active_skills_compiled = skills_db.skills.len();
    let support_gems_compiled = skills_db.supports.len();
    let base_items_compiled = bases_db.items.len();

    skills_db.save_json(&out_dir.join("compiled_skills.json"))?;
    bases_db.save_json(&out_dir.join("compiled_bases.json"))?;

    // Copy latest tree.json if present
    let tree_src = pob2_root
        .join("src")
        .join("TreeData")
        .join("0_5")
        .join("tree.json");
    if tree_src.exists() {
        fs::copy(&tree_src, out_dir.join("tree.json"))?;
    }

    Ok(CompileReport {
        active_skills_compiled,
        support_gems_compiled,
        base_items_compiled,
    })
}

/// Compile `src/Data/Skills/{act_dex,act_int,act_str,sup_dex,sup_int,sup_str,other}.lua`.
pub fn compile_skills_dir(skills_dir: &Path) -> Result<SkillDatabase, DataError> {
    let mut db = SkillDatabase::default();
    let files = [
        "act_dex.lua",
        "act_int.lua",
        "act_str.lua",
        "sup_dex.lua",
        "sup_int.lua",
        "sup_str.lua",
        "other.lua",
    ];

    for file in files {
        let path = skills_dir.join(file);
        if !path.exists() {
            continue;
        }
        let src = fs::read_to_string(&path)?;
        let entries = parse_pob2_lua_file(&src);

        for (skill_id, val) in entries {
            let Some(tbl) = val.as_table() else { continue };
            let name = tbl
                .get("name")
                .and_then(LuaValue::as_str)
                .unwrap_or(&skill_id)
                .to_string();
            let is_support = tbl
                .get("support")
                .and_then(LuaValue::as_bool)
                .unwrap_or(false);

            if is_support {
                let sup = extract_support(&skill_id, &name, tbl);
                let key = sup.name.to_ascii_lowercase();
                db.support_id_index
                    .insert(skill_id.to_ascii_lowercase(), key.clone());
                db.supports.insert(key, sup);
            } else {
                let skill = extract_active_skill(&skill_id, &name, tbl);
                let key = skill.name.to_ascii_lowercase();
                db.skill_id_index
                    .insert(skill_id.to_ascii_lowercase(), key.clone());
                // Prefer Player skills over monster/variant collisions
                if !db.skills.contains_key(&key) || skill_id.ends_with("Player") {
                    db.skills.insert(key, skill);
                }
            }
        }
    }

    Ok(db)
}

fn extract_active_skill(
    skill_id: &str,
    name: &str,
    tbl: &BTreeMap<String, LuaValue>,
) -> SkillDefinition {
    let skill_types = tbl
        .get("skillTypes")
        .and_then(LuaValue::as_table)
        .cloned()
        .unwrap_or_default();

    let has_type = |t: &str| {
        skill_types
            .get(&format!("SkillType.{t}"))
            .and_then(LuaValue::as_bool)
            .unwrap_or(false)
    };

    let is_attack = has_type("Attack");
    let is_spell = has_type("Spell");
    let is_melee = has_type("Melee");
    let is_projectile = has_type("Projectile");
    let is_area = has_type("Area");
    let is_minion = has_type("CreatesMinion") || has_type("Minion");
    let is_totem = has_type("SummonsTotem") || has_type("Totem");
    let is_trigger = has_type("Triggers") || has_type("Triggerable") && has_type("OngoingSkill");
    let is_curse = has_type("Curse") || has_type("Hex");
    let is_aura_or_buff = has_type("Persistent")
        || has_type("HasReservation")
        || has_type("Aura")
        || has_type("Buff") && !has_type("Damage");

    let primary_damage_type = if has_type("Lightning") {
        DamageType::Lightning
    } else if has_type("Cold") {
        DamageType::Cold
    } else if has_type("Fire") {
        DamageType::Fire
    } else if has_type("Chaos") {
        DamageType::Chaos
    } else {
        DamageType::Physical
    };

    let cast_time = tbl
        .get("castTime")
        .and_then(LuaValue::as_f64)
        .unwrap_or(1.0)
        .max(0.1);

    // Extract top-level `levels` table
    let mut levels: BTreeMap<u32, SkillLevelData> = BTreeMap::new();
    let mut default_spirit = 0.0;
    let mut default_crit = if is_spell { 7.0 } else { 5.0 };
    let mut default_mult = 1.0;

    if let Some(lvls) = tbl.get("levels").and_then(LuaValue::as_table) {
        for (k, v) in lvls {
            let Ok(lvl_num) = k.parse::<u32>() else { continue };
            let Some(lt) = v.as_table() else { continue };
            let spirit_flat = lt
                .get("spiritReservationFlat")
                .and_then(LuaValue::as_f64)
                .unwrap_or(0.0);
            let crit = lt.get("critChance").and_then(LuaValue::as_f64);
            let base_mult = lt.get("baseMultiplier").and_then(LuaValue::as_f64);
            let atk_spd_mult = lt.get("attackSpeedMultiplier").and_then(LuaValue::as_f64);
            let mana_cost = lt
                .get("cost")
                .and_then(|c| c.get("Mana"))
                .and_then(LuaValue::as_f64)
                .unwrap_or(0.0);
            let level_req = lt
                .get("levelRequirement")
                .and_then(LuaValue::as_f64)
                .unwrap_or(0.0) as u32;

            if lvl_num == 20 || (default_spirit == 0.0 && spirit_flat > 0.0) {
                if spirit_flat > 0.0 {
                    default_spirit = spirit_flat;
                }
                if let Some(c) = crit {
                    default_crit = c;
                }
                if let Some(bm) = base_mult {
                    default_mult = bm;
                }
            }

            levels.insert(
                lvl_num,
                SkillLevelData {
                    level_requirement: level_req,
                    base_multiplier: base_mult,
                    attack_speed_multiplier: atk_spd_mult,
                    crit_chance: crit,
                    mana_cost,
                    spirit_reservation_flat: spirit_flat,
                    ..Default::default()
                },
            );
        }
    }

    // Extract statSets[1] positional spell damage, constantStats conversion, and baseEffectiveness
    let mut base_eff = default_mult;
    let mut const_conv = [0.0_f64; 4]; // Fire, Cold, Lightning, Chaos
    let mut base_min_l20 = 0.0;
    let mut base_max_l20 = 0.0;

    if let Some(stat_sets) = tbl.get("statSets").and_then(LuaValue::as_table) {
        if let Some(ss1) = stat_sets.get("1").and_then(LuaValue::as_table) {
            if let Some(be) = ss1.get("baseEffectiveness").and_then(LuaValue::as_f64) {
                if !is_attack {
                    base_eff = be;
                }
            }

            // Parse constantStats: `{ { "stat_name", value }, ... }`
            if let Some(cs) = ss1.get("constantStats").and_then(LuaValue::as_array) {
                for entry in cs {
                    if let Some(pair) = entry.as_array() {
                        if let (Some(stat_name), Some(val)) = (
                            pair.first().and_then(LuaValue::as_str),
                            pair.get(1).and_then(LuaValue::as_f64),
                        ) {
                            apply_const_stat(stat_name, val, &mut const_conv);
                        }
                    }
                }
            }

            // Map `stats` array names -> per-level positional values in `statSets[1].levels`
            let stat_names: Vec<String> = ss1
                .get("stats")
                .map(LuaValue::string_list)
                .unwrap_or_default();

            if let Some(ss_levels) = ss1.get("levels").and_then(LuaValue::as_table) {
                for (k, v) in ss_levels {
                    let Ok(lvl_num) = k.parse::<u32>() else { continue };
                    let entry = levels.entry(lvl_num).or_default();
                    entry.phys_to_fire = const_conv[0];
                    entry.phys_to_cold = const_conv[1];
                    entry.phys_to_lightning = const_conv[2];
                    entry.phys_to_chaos = const_conv[3];

                    if let Some(lt) = v.as_table() {
                        for (idx, stat_name) in stat_names.iter().enumerate() {
                            let pos_key = (idx + 1).to_string();
                            if let Some(val) = lt.get(&pos_key).and_then(LuaValue::as_f64) {
                                apply_level_stat(stat_name, val, entry);
                            }
                        }
                    } else if let Some(arr) = v.as_array() {
                        for (idx, stat_name) in stat_names.iter().enumerate() {
                            if let Some(val) = arr.get(idx).and_then(LuaValue::as_f64) {
                                apply_level_stat(stat_name, val, entry);
                            }
                        }
                    }

                    if lvl_num == 20 {
                        let sum_min: f64 = entry.spell_min.iter().sum();
                        let sum_max: f64 = entry.spell_max.iter().sum();
                        if sum_max > 0.0 {
                            base_min_l20 = sum_min;
                            base_max_l20 = sum_max;
                        }
                    }
                }
            }
        }
    }

    let phys_conv = match primary_damage_type {
        DamageType::Fire => const_conv[0] / 100.0,
        DamageType::Cold => const_conv[1] / 100.0,
        DamageType::Lightning => const_conv[2] / 100.0,
        DamageType::Chaos => const_conv[3] / 100.0,
        DamageType::Physical => 0.0,
    };

    SkillDefinition {
        id: skill_id.to_string(),
        name: name.to_string(),
        is_attack,
        is_spell,
        is_melee,
        is_projectile,
        is_area,
        is_minion,
        is_totem,
        is_trigger,
        is_aura_or_buff,
        is_curse,
        damage_effectiveness: base_eff,
        base_cast_time: cast_time,
        base_crit_chance: default_crit,
        base_min_damage: base_min_l20,
        base_max_damage: base_max_l20,
        primary_damage_type,
        spirit_reservation: default_spirit,
        mana_reservation_pct: 0.0,
        phys_conversion: phys_conv,
        buff_mods: Vec::new(),
        levels,
    }
}

fn apply_const_stat(stat_name: &str, val: f64, conv: &mut [f64; 4]) {
    match stat_name {
        "skill_physical_damage_%_to_convert_to_fire" => conv[0] = val,
        "skill_physical_damage_%_to_convert_to_cold" => conv[1] = val,
        "skill_physical_damage_%_to_convert_to_lightning" => conv[2] = val,
        "skill_physical_damage_%_to_convert_to_chaos" => conv[3] = val,
        _ => {}
    }
}

fn apply_level_stat(stat_name: &str, val: f64, entry: &mut SkillLevelData) {
    match stat_name {
        "spell_minimum_base_physical_damage" => entry.spell_min[0] = val,
        "spell_maximum_base_physical_damage" => entry.spell_max[0] = val,
        "spell_minimum_base_fire_damage" => entry.spell_min[1] = val,
        "spell_maximum_base_fire_damage" => entry.spell_max[1] = val,
        "spell_minimum_base_cold_damage" => entry.spell_min[2] = val,
        "spell_maximum_base_cold_damage" => entry.spell_max[2] = val,
        "spell_minimum_base_lightning_damage" => entry.spell_min[3] = val,
        "spell_maximum_base_lightning_damage" => entry.spell_max[3] = val,
        "spell_minimum_base_chaos_damage" => entry.spell_min[4] = val,
        "spell_maximum_base_chaos_damage" => entry.spell_max[4] = val,
        "skill_physical_damage_%_to_convert_to_fire" => entry.phys_to_fire = val,
        "skill_physical_damage_%_to_convert_to_cold" => entry.phys_to_cold = val,
        "skill_physical_damage_%_to_convert_to_lightning" => entry.phys_to_lightning = val,
        "skill_physical_damage_%_to_convert_to_chaos" => entry.phys_to_chaos = val,
        _ => {}
    }
}

fn extract_support(
    skill_id: &str,
    name: &str,
    tbl: &BTreeMap<String, LuaValue>,
) -> SupportDefinition {
    let mut sup = SupportDefinition {
        id: skill_id.to_string(),
        name: name.to_string(),
        ..Default::default()
    };

    // Extract level 1 spiritReservationFlat / manaMultiplier
    if let Some(lvls) = tbl.get("levels").and_then(LuaValue::as_table) {
        if let Some(l1) = lvls.get("1").and_then(LuaValue::as_table) {
            if let Some(s) = l1.get("spiritReservationFlat").and_then(LuaValue::as_f64) {
                sup.spirit_reservation_flat = s;
            }
            if let Some(m) = l1.get("manaMultiplier").and_then(LuaValue::as_f64) {
                sup.mana_cost_multiplier = 1.0 + m / 100.0;
            }
            if let Some(sm) = l1.get("spiritReservationPercent").and_then(LuaValue::as_f64) {
                sup.spirit_cost_multiplier = 1.0 + sm / 100.0;
            }
        }
    }

    // Extract constantStats + statMap from statSets[1]
    let mut const_vals: HashMap<String, f64> = HashMap::new();
    if let Some(stat_sets) = tbl.get("statSets").and_then(LuaValue::as_table) {
        if let Some(ss1) = stat_sets.get("1").and_then(LuaValue::as_table) {
            if let Some(cs) = ss1.get("constantStats").and_then(LuaValue::as_array) {
                for entry in cs {
                    if let Some(pair) = entry.as_array() {
                        if let (Some(sn), Some(val)) = (
                            pair.first().and_then(LuaValue::as_str),
                            pair.get(1).and_then(LuaValue::as_f64),
                        ) {
                            const_vals.insert(sn.to_string(), val);
                        }
                    }
                }
            }

            // Map well-known PoE2 support stat IDs directly
            for (stat_id, &val) in &const_vals {
                let lc = stat_id.to_ascii_lowercase();
                if lc.contains("attack_speed_+%_final") {
                    sup.more_attack_speed_pct += val;
                } else if lc.contains("cast_speed_+%_final") {
                    sup.more_cast_speed_pct += val;
                } else if lc.contains("elemental_damage_+%_final")
                    || lc.contains("lightning_damage_+%_final")
                    || lc.contains("cold_damage_+%_final")
                    || lc.contains("fire_damage_+%_final")
                {
                    sup.more_elemental_damage_pct += val;
                } else if lc.contains("physical_damage_+%_final") {
                    sup.more_physical_damage_pct += val;
                } else if lc.contains("spell_damage_+%_final") {
                    sup.more_spell_damage_pct += val;
                } else if lc.contains("melee_damage_+%_final") {
                    sup.more_melee_damage_pct += val;
                } else if lc.contains("projectile_damage_+%_final") {
                    sup.more_projectile_damage_pct += val;
                } else if lc.contains("area_damage_+%_final") {
                    sup.more_area_damage_pct += val;
                } else if lc.contains("damage_over_time_+%_final") {
                    sup.more_dot_damage_pct += val;
                } else if lc.contains("critical_strike_chance_+%_final") {
                    sup.more_crit_chance_pct += val;
                } else if lc.contains("critical_strike_multiplier_+%_final")
                    || lc.contains("critical_damage_+%_final")
                {
                    sup.more_crit_damage_pct += val;
                } else if lc.contains("damage_+%_final") {
                    sup.more_damage_pct += val;
                }
            }
        }
    }

    sup
}

/// Compile all `src/Data/Bases/*.lua` files into a [`BaseItemDatabase`].
pub fn compile_bases_dir(bases_dir: &Path) -> Result<BaseItemDatabase, DataError> {
    let mut db = BaseItemDatabase::default();
    if !bases_dir.exists() {
        return Ok(db);
    }

    for entry in fs::read_dir(bases_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("lua") {
            continue;
        }
        let src = fs::read_to_string(&path)?;
        let entries = parse_pob2_lua_file(&src);

        for (base_name, val) in entries {
            let Some(tbl) = val.as_table() else { continue };
            let item_type = tbl
                .get("type")
                .and_then(LuaValue::as_str)
                .unwrap_or("")
                .to_string();
            let implicit = tbl
                .get("implicit")
                .and_then(LuaValue::as_str)
                .map(str::to_string);
            let spirit = tbl.get("spirit").and_then(LuaValue::as_f64).unwrap_or(0.0);

            let tags: Vec<String> = tbl
                .get("tags")
                .and_then(LuaValue::as_table)
                .map(|t| {
                    t.iter()
                        .filter(|(_, v)| v.as_bool().unwrap_or(false))
                        .map(|(k, _)| k.clone())
                        .collect()
                })
                .unwrap_or_default();

            let weapon = tbl.get("weapon").and_then(LuaValue::as_table).map(|w| {
                WeaponBaseStats {
                    physical_min: w.get("PhysicalMin").and_then(LuaValue::as_f64).unwrap_or(0.0),
                    physical_max: w.get("PhysicalMax").and_then(LuaValue::as_f64).unwrap_or(0.0),
                    crit_chance_base: w
                        .get("CritChanceBase")
                        .and_then(LuaValue::as_f64)
                        .unwrap_or(5.0),
                    attack_rate_base: w
                        .get("AttackRateBase")
                        .and_then(LuaValue::as_f64)
                        .unwrap_or(1.2),
                    range: w.get("Range").and_then(LuaValue::as_f64).unwrap_or(10.0),
                }
            });

            let armour = tbl.get("armour").and_then(LuaValue::as_table).map(|a| {
                ArmourBaseStats {
                    armour: a
                        .get("Armour")
                        .or_else(|| a.get("ArmourBaseMax"))
                        .and_then(LuaValue::as_f64)
                        .unwrap_or(0.0),
                    evasion: a
                        .get("Evasion")
                        .or_else(|| a.get("EvasionBaseMax"))
                        .and_then(LuaValue::as_f64)
                        .unwrap_or(0.0),
                    energy_shield: a
                        .get("EnergyShield")
                        .or_else(|| a.get("EnergyShieldBaseMax"))
                        .and_then(LuaValue::as_f64)
                        .unwrap_or(0.0),
                    block_chance: a
                        .get("BlockChance")
                        .and_then(LuaValue::as_f64)
                        .unwrap_or(0.0),
                    movement_penalty: a
                        .get("MovementPenalty")
                        .and_then(LuaValue::as_f64)
                        .unwrap_or(0.0),
                }
            });

            let req = tbl
                .get("req")
                .and_then(LuaValue::as_table)
                .map(|r| BaseItemRequirements {
                    level: r.get("level").and_then(LuaValue::as_f64).unwrap_or(0.0) as u32,
                    str_req: r.get("str").and_then(LuaValue::as_f64).unwrap_or(0.0) as u32,
                    dex_req: r.get("dex").and_then(LuaValue::as_f64).unwrap_or(0.0) as u32,
                    int_req: r.get("int").and_then(LuaValue::as_f64).unwrap_or(0.0) as u32,
                })
                .unwrap_or_default();

            db.items.insert(
                base_name.to_ascii_lowercase(),
                BaseItem {
                    name: base_name,
                    item_type,
                    tags,
                    implicit,
                    spirit,
                    weapon,
                    armour,
                    req,
                },
            );
        }
    }

    Ok(db)
}
