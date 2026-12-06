use por_data::{BossPreset, DamageType, EnemyProfile, GameData, SkillDefinition};
use por_pob::{BuildDocument, ParsedItem, SkillGroup};
use serde::{Deserialize, Serialize};

use crate::mod_db::{CalcContext, ModDB, mod_flags};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OffenceSummary {
    pub main_skill_name: String,
    pub main_skill_level: u32,
    pub support_count: usize,
    pub linked_supports: Vec<String>,
    pub is_attack: bool,
    pub is_spell: bool,
    pub is_dual_wielding: bool,
    pub average_hit: f64,
    pub attacks_or_casts_per_sec: f64,
    pub hit_chance_pct: f64,
    pub crit_chance_pct: f64,
    pub crit_multiplier_pct: f64,
    /// DPS against the build's configured enemy preset.
    pub hit_dps: f64,
    /// Hit DPS explicitly evaluated against PoE2 Pinnacle Boss resistances & armour.
    pub pinnacle_boss_dps: f64,
    /// Ailment DoT DPS (Ignite + Bleed + Poison) on Pinnacle Boss.
    pub dot_dps: f64,
    pub ignite_dps: f64,
    pub bleed_dps: f64,
    pub poison_dps: f64,
    pub combined_pinnacle_dps: f64,
    /// Sum of `combined_pinnacle_dps` across all enabled skills marked `includeInFullDPS`.
    pub full_dps: f64,
}

/// Compute offence stats, multi-stage conversion/extra damage, ailments, Pinnacle Boss DPS,
/// and FullDPS across all `includeInFullDPS` skill groups.
pub fn compute_offence(
    doc: &BuildDocument,
    data: &GameData,
    db: &ModDB,
    base_ctx: &CalcContext,
    dexterity: f64,
    configured_enemy: &EnemyProfile,
) -> OffenceSummary {
    let Some((main_group, main_skill, main_lvl)) = select_main_skill(doc, data) else {
        return OffenceSummary {
            main_skill_name: "None".to_string(),
            ..Default::default()
        };
    };

    let mut summary = evaluate_skill_group(
        doc,
        data,
        db,
        base_ctx,
        dexterity,
        configured_enemy,
        main_group,
        &main_skill,
        main_lvl,
    );

    // Compute FullDPS by summing all enabled `includeInFullDPS` groups (fallback to main skill)
    let mut full_dps = 0.0;
    let mut any_full = false;
    for group in doc.active_skills() {
        if !group.enabled || !group.include_in_full_dps {
            continue;
        }
        if let Some((sk, lvl)) = first_damage_skill_in_group(group, data) {
            any_full = true;
            let count = group
                .gems
                .iter()
                .find(|g| g.enabled && !g.is_support)
                .map(|g| g.count.max(1))
                .unwrap_or(1) as f64;
            let sub = evaluate_skill_group(
                doc,
                data,
                db,
                base_ctx,
                dexterity,
                configured_enemy,
                group,
                &sk,
                lvl,
            );
            full_dps += sub.combined_pinnacle_dps * count;
        }
    }
    summary.full_dps = if any_full {
        full_dps.round()
    } else {
        summary.combined_pinnacle_dps
    };

    summary
}

#[allow(clippy::too_many_arguments)]
fn evaluate_skill_group(
    doc: &BuildDocument,
    data: &GameData,
    db: &ModDB,
    base_ctx: &CalcContext,
    dexterity: f64,
    configured_enemy: &EnemyProfile,
    group: &SkillGroup,
    skill_def: &SkillDefinition,
    gem_level: u32,
) -> OffenceSummary {
    // 1. Build skill-specific CalcContext with weapon & skill flags
    let mut ctx = base_ctx.clone();
    if skill_def.is_attack {
        ctx.flags |= mod_flags::ATTACK | mod_flags::HIT;
    }
    if skill_def.is_spell {
        ctx.flags |= mod_flags::SPELL | mod_flags::HIT;
    }
    if skill_def.is_melee {
        ctx.flags |= mod_flags::MELEE;
    }
    if skill_def.is_projectile {
        ctx.flags |= mod_flags::PROJECTILE;
    }
    if skill_def.is_area {
        ctx.flags |= mod_flags::AREA;
    }
    if skill_def.is_minion {
        ctx.flags |= mod_flags::MINION;
    }
    if skill_def.is_totem {
        ctx.flags |= mod_flags::TOTEM;
    }

    let w1 = equipped_item(doc, "Weapon 1");
    let w2 = equipped_item(doc, "Weapon 2");
    if let Some(w) = w1 {
        ctx.flags |= weapon_flags(w, data);
    }
    let is_dual_wielding = w1.map(is_weapon_item).unwrap_or(false)
        && w2.map(is_weapon_item).unwrap_or(false);
    ctx.set_condition("DualWielding", is_dual_wielding);
    let using_shield = w2
        .map(|i| {
            let b = i.base_type.to_ascii_lowercase();
            b.contains("shield") || b.contains("buckler") || i.block_chance.is_some()
        })
        .unwrap_or(false);
    ctx.set_condition("UsingShield", using_shield);

    let bonus_levels = db.sum_base_ctx(&["SkillGemLevel"], &ctx).round() as u32;
    let effective_level = (gem_level + bonus_levels).min(40);
    let level_data = skill_def.level_data(effective_level);

    // 2. Aggregate linked support gems
    let mut linked_supports = Vec::new();
    let mut sup_more_dmg = 1.0;
    let mut sup_more_ele = 1.0;
    let mut sup_more_phys = 1.0;
    let mut sup_more_spell = 1.0;
    let mut sup_more_melee = 1.0;
    let mut sup_more_proj = 1.0;
    let mut sup_more_area = 1.0;
    let mut sup_more_dot = 1.0;
    let mut sup_more_atk_spd = 1.0;
    let mut sup_more_cast_spd = 1.0;
    let mut sup_more_crit_chance = 1.0;
    let mut sup_more_crit_dmg = 1.0;
    let mut sup_added = [0.0_f64; 5];

    for gem in &group.gems {
        if !gem.enabled || !gem.is_support {
            continue;
        }
        linked_supports.push(gem.name_spec.clone());
        let sup = data
            .skills
            .find_support(&gem.name_spec)
            .or_else(|| data.skills.find_support(&gem.skill_id));
        if let Some(sup) = sup {
            sup_more_dmg *= (1.0 + sup.more_damage_pct / 100.0).max(0.0);
            sup_more_ele *= (1.0 + sup.more_elemental_damage_pct / 100.0).max(0.0);
            sup_more_phys *= (1.0 + sup.more_physical_damage_pct / 100.0).max(0.0);
            sup_more_spell *= (1.0 + sup.more_spell_damage_pct / 100.0).max(0.0);
            sup_more_melee *= (1.0 + sup.more_melee_damage_pct / 100.0).max(0.0);
            sup_more_proj *= (1.0 + sup.more_projectile_damage_pct / 100.0).max(0.0);
            sup_more_area *= (1.0 + sup.more_area_damage_pct / 100.0).max(0.0);
            sup_more_dot *= (1.0 + sup.more_dot_damage_pct / 100.0).max(0.0);
            sup_more_atk_spd *= (1.0 + sup.more_attack_speed_pct / 100.0).max(0.0);
            sup_more_cast_spd *= (1.0 + sup.more_cast_speed_pct / 100.0).max(0.0);
            sup_more_crit_chance *= (1.0 + sup.more_crit_chance_pct / 100.0).max(0.0);
            sup_more_crit_dmg *= (1.0 + sup.more_crit_damage_pct / 100.0).max(0.0);
            if let Some(dt) = sup.added_type {
                sup_added[dmg_idx(dt)] += (sup.added_min + sup.added_max) * 0.5;
            }
        } else {
            sup_more_dmg *= 1.15;
        }
    }

    // 3. Base flat damage [Phys, Fire, Cold, Lightning, Chaos]
    let mut flat = [0.0_f64; 5];
    let mut base_aps = 1.0 / skill_def.base_cast_time.max(0.15);
    let mut base_crit = level_data
        .and_then(|ld| ld.crit_chance)
        .unwrap_or(skill_def.base_crit_chance);

    if skill_def.is_attack {
        let mut w_aps_sum = 0.0;
        let mut w_crit_sum = 0.0;
        let mut w_count = 0.0;

        for w in [w1, if is_dual_wielding { w2 } else { None }]
            .into_iter()
            .flatten()
        {
            let (wf, aps, crit) = extract_weapon_stats(w, data, skill_def.primary_damage_type);
            for i in 0..5 {
                flat[i] += wf[i];
            }
            w_aps_sum += aps;
            w_crit_sum += crit;
            w_count += 1.0;
        }

        if w_count > 0.0 {
            for v in &mut flat {
                *v /= w_count;
            }
            base_aps = w_aps_sum / w_count;
            base_crit = w_crit_sum / w_count;
        }
        if flat.iter().sum::<f64>() == 0.0 {
            flat[0] = 60.0;
        }

        // Apply skill's per-level attackSpeedMultiplier (e.g. -10% on Lightning Arrow)
        if let Some(asm) = level_data.and_then(|ld| ld.attack_speed_multiplier) {
            base_aps *= (1.0 + asm / 100.0).max(0.1);
        }

        // Global & Attack added flat damage (including PerStat like HoWA!)
        let types = ["Physical", "Fire", "Cold", "Lightning", "Chaos"];
        for (i, ty) in types.iter().enumerate() {
            let added = db.sum_base_ctx(
                &[
                    &format!("AddedGlobal{ty}Avg"),
                    &format!("AddedAttack{ty}Avg"),
                ],
                &ctx,
            ) + sup_added[i];
            flat[i] += added;
        }

        // Exact per-level baseMultiplier if compiled, otherwise fallback scaling
        let eff = if let Some(bm) = level_data.and_then(|ld| ld.base_multiplier) {
            bm
        } else {
            let lvl_scale = 1.0 + (effective_level as f64 - 20.0) * 0.05;
            (skill_def.damage_effectiveness * lvl_scale.max(0.3)).max(0.1)
        };
        for v in &mut flat {
            *v *= eff;
        }
    } else {
        // Spell base damage from compiled exact `SkillLevelData`, or fallback L20 scaling
        let mut used_exact = false;
        if let Some(ld) = level_data {
            let mut sum = 0.0;
            for (f, (lo, hi)) in flat.iter_mut().zip(ld.spell_min.iter().zip(&ld.spell_max)) {
                let avg = (lo + hi) * 0.5;
                *f += avg;
                sum += avg;
            }
            if sum > 0.0 {
                used_exact = true;
            }
        }
        if !used_exact {
            let lvl_scale = 1.11_f64.powf(effective_level as f64 - 20.0);
            let base_avg =
                ((skill_def.base_min_damage + skill_def.base_max_damage) * 0.5) * lvl_scale;
            flat[dmg_idx(skill_def.primary_damage_type)] += base_avg;
        }

        let dmg_eff = level_data
            .and_then(|ld| ld.damage_effectiveness)
            .unwrap_or(skill_def.damage_effectiveness);
        let types = ["Physical", "Fire", "Cold", "Lightning", "Chaos"];
        for (i, ty) in types.iter().enumerate() {
            let added = db.sum_base_ctx(
                &[
                    &format!("AddedGlobal{ty}Avg"),
                    &format!("AddedSpell{ty}Avg"),
                ],
                &ctx,
            ) + sup_added[i];
            flat[i] += added * dmg_eff;
        }
    }

    // 4. Multi-stage Conversion & Gain-as-Extra chain (Phys -> Lightning -> Cold -> Fire -> Chaos)
    let mut converted = flat;
    let mut extra = [0.0_f64; 5];

    // Step A: Physical conversion (skill innate + gear/tree)
    let skill_p2f = level_data.map(|l| l.phys_to_fire).unwrap_or(0.0);
    let skill_p2c = level_data.map(|l| l.phys_to_cold).unwrap_or(0.0);
    let skill_p2l = level_data.map(|l| l.phys_to_lightning).unwrap_or(0.0);
    let skill_p2ch = level_data.map(|l| l.phys_to_chaos).unwrap_or(0.0);
    let fallback_conv = if skill_p2f + skill_p2c + skill_p2l + skill_p2ch == 0.0 {
        skill_def.phys_conversion * 100.0
    } else {
        0.0
    };

    let mut p2f = skill_p2f
        + db.sum_base_ctx(&["PhysicalDamageConvertToFire"], &ctx)
        + if skill_def.primary_damage_type == DamageType::Fire {
            fallback_conv
        } else {
            0.0
        };
    let mut p2c = skill_p2c
        + db.sum_base_ctx(&["PhysicalDamageConvertToCold"], &ctx)
        + if skill_def.primary_damage_type == DamageType::Cold {
            fallback_conv
        } else {
            0.0
        };
    let mut p2l = skill_p2l
        + db.sum_base_ctx(&["PhysicalDamageConvertToLightning"], &ctx)
        + if skill_def.primary_damage_type == DamageType::Lightning {
            fallback_conv
        } else {
            0.0
        };
    let mut p2ch = skill_p2ch
        + db.sum_base_ctx(&["PhysicalDamageConvertToChaos"], &ctx)
        + if skill_def.primary_damage_type == DamageType::Chaos {
            fallback_conv
        } else {
            0.0
        };

    let avatar_of_fire = db.flag_ctx("AvatarOfFire", &ctx);
    if avatar_of_fire {
        p2f += 75.0;
    }

    let p_sum = p2f + p2c + p2l + p2ch;
    if p_sum > 100.0 {
        let scale = 100.0 / p_sum;
        p2f *= scale;
        p2c *= scale;
        p2l *= scale;
        p2ch *= scale;
    }
    let phys_orig = converted[0];
    converted[0] *= (1.0 - (p2f + p2c + p2l + p2ch) / 100.0).max(0.0);
    converted[1] += phys_orig * (p2f / 100.0);
    converted[2] += phys_orig * (p2c / 100.0);
    converted[3] += phys_orig * (p2l / 100.0);
    converted[4] += phys_orig * (p2ch / 100.0);

    // Step B: Gain as Extra (e.g., Archmage: Gain 8% as Extra Lightning per 100 Mana)
    let type_names = ["Physical", "Fire", "Cold", "Lightning", "Chaos"];
    for src_i in 0..4 {
        let src_val = flat[src_i].max(converted[src_i]);
        if src_val <= 0.0 {
            continue;
        }
        for dst_i in 0..5 {
            let pct = db.sum_base_ctx(
                &[&format!(
                    "{}DamageGainAs{}",
                    type_names[src_i], type_names[dst_i]
                )],
                &ctx,
            );
            if pct > 0.0 {
                extra[dst_i] += src_val * (pct / 100.0);
            }
        }
    }

    for i in 0..5 {
        converted[i] += extra[i];
    }
    if avatar_of_fire {
        // Deal no non-fire damage
        converted[0] = 0.0;
        converted[2] = 0.0;
        converted[3] = 0.0;
        converted[4] = 0.0;
    }

    // 5. Increased & More multipliers per damage type
    // Rage grants +1% more Attack Damage per Rage stack in PoE2
    let rage_stacks = ctx.multipliers.get("Rage").copied().unwrap_or(0.0);
    let rage_more = if skill_def.is_attack && rage_stacks > 0.0 {
        1.0 + rage_stacks / 100.0
    } else {
        1.0
    };

    let mut scaled = [0.0_f64; 5];
    for i in 0..5 {
        if converted[i] <= 0.0 {
            continue;
        }
        let mut inc_names: Vec<&str> = vec!["Damage"];
        if skill_def.is_attack {
            inc_names.push("AttackDamage");
        }
        if skill_def.is_spell {
            inc_names.push("SpellDamage");
        }
        if skill_def.is_projectile {
            inc_names.push("ProjectileDamage");
        }
        if skill_def.is_melee {
            inc_names.push("MeleeDamage");
        }
        if skill_def.is_area {
            inc_names.push("AreaDamage");
        }
        match i {
            0 => inc_names.push("PhysicalDamage"),
            1 => {
                inc_names.push("FireDamage");
                inc_names.push("ElementalDamage");
            }
            2 => {
                inc_names.push("ColdDamage");
                inc_names.push("ElementalDamage");
            }
            3 => {
                inc_names.push("LightningDamage");
                inc_names.push("ElementalDamage");
            }
            4 => inc_names.push("ChaosDamage"),
            _ => {}
        }

        let inc_mult = (1.0 + db.sum_inc_ctx(&inc_names, &ctx) / 100.0).max(0.1);
        let mut more_mult = db.more_multiplier_ctx(&inc_names, &ctx) * sup_more_dmg * rage_more;
        if skill_def.is_spell {
            more_mult *= sup_more_spell;
        }
        if skill_def.is_melee {
            more_mult *= sup_more_melee;
        }
        if skill_def.is_projectile {
            more_mult *= sup_more_proj;
        }
        if skill_def.is_area {
            more_mult *= sup_more_area;
        }
        if i == 0 {
            more_mult *= sup_more_phys;
        } else if (1..=3).contains(&i) {
            more_mult *= sup_more_ele;
        }

        scaled[i] = converted[i] * inc_mult * more_mult;
    }

    // 6. Attack / Cast Speed (Dual-wield grants +10% more attack speed)
    let speed = if skill_def.is_attack {
        let inc = (1.0 + db.sum_inc_ctx(&["AttackSpeed"], &ctx) / 100.0).max(0.1);
        let dw_more = if is_dual_wielding { 1.10 } else { 1.0 };
        let more = db.more_multiplier_ctx(&["AttackSpeed"], &ctx) * sup_more_atk_spd * dw_more;
        base_aps * inc * more
    } else {
        let inc = (1.0 + db.sum_inc_ctx(&["CastSpeed"], &ctx) / 100.0).max(0.1);
        let more = db.more_multiplier_ctx(&["CastSpeed"], &ctx) * sup_more_cast_spd;
        base_aps * inc * more
    };

    // 7. Crit Chance & PoE2 Crit Damage Bonus (base +100% -> 2.0x)
    let (crit_chance_pct, crit_multiplier_pct) = if db.flag_ctx("NeverCrit", &ctx) {
        (0.0, 200.0)
    } else {
        let cc_base = base_crit + db.sum_base_ctx(&["CritChanceBase"], &ctx);
        let cc_inc = (1.0 + db.sum_inc_ctx(&["CritChance"], &ctx) / 100.0).max(0.0);
        let cc_more = db.more_multiplier_ctx(&["CritChance"], &ctx) * sup_more_crit_chance;
        let cc = (cc_base * cc_inc * cc_more).clamp(0.0, 100.0);

        let bonus_base = 100.0 + db.sum_base_ctx(&["CritMultiplier"], &ctx);
        let bonus_inc = (1.0 + db.sum_inc_ctx(&["CritMultiplier"], &ctx) / 100.0).max(0.0);
        let bonus_more = db.more_multiplier_ctx(&["CritMultiplier"], &ctx) * sup_more_crit_dmg;
        let cm = 100.0 + (bonus_base * bonus_inc * bonus_more).max(0.0);
        (cc, cm)
    };
    let crit_factor = 1.0 + (crit_chance_pct / 100.0) * ((crit_multiplier_pct - 100.0) / 100.0);

    // 8. Hit Chance (Attacks check Accuracy vs Enemy Evasion; Spells always hit)
    let accuracy = db.calc_stat_ctx(&["Accuracy"], 6.0 * dexterity + 120.0, &ctx);
    let hit_chance_for = |enemy: &EnemyProfile| -> f64 {
        if !skill_def.is_attack || db.flag_ctx("CannotBeEvaded", &ctx) {
            100.0
        } else {
            let denom = accuracy + (enemy.evasion / 4.0).powf(0.9);
            ((accuracy / denom) * 100.0).clamp(5.0, 100.0)
        }
    };

    // 9. Enemy Debuffs from `<Config>` (Shock, Exposure, Withered)
    let shock_mult = if ctx.conditions.contains("EnemyShocked") {
        let mag = 20.0 * (1.0 + db.sum_inc_ctx(&["ShockMagnitude"], &ctx) / 100.0);
        1.0 + (mag.clamp(0.0, 100.0) / 100.0)
    } else {
        1.0
    };
    let withered_stacks = ctx
        .multipliers
        .get("WitheredStack")
        .copied()
        .unwrap_or(0.0)
        .clamp(0.0, 10.0);
    let chaos_taken_mult = 1.0 + (withered_stacks * 0.05);
    let exposure_fire = if ctx.conditions.contains("FireExposure") { 20.0 } else { 0.0 };
    let exposure_cold = if ctx.conditions.contains("ColdExposure") { 20.0 } else { 0.0 };
    let exposure_light = if ctx.conditions.contains("LightningExposure") { 20.0 } else { 0.0 };

    let eval_against = |enemy: &EnemyProfile| -> (f64, f64, f64, f64, f64) {
        let hc = hit_chance_for(enemy);
        let fire_pen = db.sum_base_ctx(&["FirePenetration"], &ctx) + exposure_fire;
        let cold_pen = db.sum_base_ctx(&["ColdPenetration"], &ctx) + exposure_cold;
        let light_pen = db.sum_base_ctx(&["LightningPenetration"], &ctx) + exposure_light;

        let phys_dr = if scaled[0] > 0.0 {
            (enemy.armour / (enemy.armour + 10.0 * scaled[0])).min(0.90)
        } else {
            0.0
        };
        let phys_dmg = scaled[0] * (1.0 - phys_dr) * shock_mult;
        let fire_dmg = scaled[1]
            * (1.0 - ((enemy.fire_resist - fire_pen).clamp(-100.0, 90.0) / 100.0))
            * shock_mult;
        let cold_dmg = scaled[2]
            * (1.0 - ((enemy.cold_resist - cold_pen).clamp(-100.0, 90.0) / 100.0))
            * shock_mult;
        let light_dmg = scaled[3]
            * (1.0 - ((enemy.lightning_resist - light_pen).clamp(-100.0, 90.0) / 100.0))
            * shock_mult;
        let chaos_dmg = scaled[4]
            * (1.0 - (enemy.chaos_resist.clamp(-100.0, 90.0) / 100.0))
            * shock_mult
            * chaos_taken_mult;

        let avg_hit = (phys_dmg + fire_dmg + cold_dmg + light_dmg + chaos_dmg) * crit_factor;
        let hit_dps = avg_hit * speed * (hc / 100.0);

        // PoE2 Ailment DoT formulas:
        // Ignite: 20% of Fire hit per sec * IgniteMagnitude
        // Bleed:  15% of Phys hit per sec * BleedMagnitude (when bleed chance > 0)
        // Poison: 20% of (Phys+Chaos) hit per sec * PoisonMagnitude (when poison chance > 0 or chaos primary)
        let dot_inc = (1.0 + db.sum_inc_ctx(&["DotDamage"], &ctx) / 100.0).max(0.1);
        let dot_more = db.more_multiplier_ctx(&["DotDamage"], &ctx) * sup_more_dot;

        let ignite_mag = (1.0 + db.sum_inc_ctx(&["IgniteMagnitude"], &ctx) / 100.0).max(0.1);
        let ignite_dps = if fire_dmg > 0.0
            && (skill_def.primary_damage_type == DamageType::Fire
                || db.sum_base_ctx(&["IgniteChance"], &ctx) > 0.0)
        {
            fire_dmg * crit_factor * 0.20 * ignite_mag * dot_inc * dot_more
        } else {
            0.0
        };

        let bleed_mag = (1.0 + db.sum_inc_ctx(&["BleedMagnitude"], &ctx) / 100.0).max(0.1);
        let bleed_dps = if phys_dmg > 0.0 && db.sum_base_ctx(&["BleedChance"], &ctx) > 0.0 {
            phys_dmg * crit_factor * 0.15 * bleed_mag * dot_inc * dot_more
        } else {
            0.0
        };

        let poison_mag = (1.0 + db.sum_inc_ctx(&["PoisonMagnitude"], &ctx) / 100.0).max(0.1);
        let poison_dps = if (phys_dmg + chaos_dmg) > 0.0
            && (skill_def.primary_damage_type == DamageType::Chaos
                || db.sum_base_ctx(&["PoisonChance"], &ctx) > 0.0)
        {
            (phys_dmg + chaos_dmg) * 0.20 * poison_mag * dot_inc * dot_more
        } else {
            0.0
        };

        (avg_hit, hit_dps, ignite_dps, bleed_dps, poison_dps)
    };

    let (avg_hit, hit_dps, _, _, _) = eval_against(configured_enemy);
    let pinnacle = BossPreset::Pinnacle.profile();
    let (_, pin_hit, pin_ignite, pin_bleed, pin_poison) = eval_against(&pinnacle);
    let pin_dot = pin_ignite + pin_bleed + pin_poison;

    OffenceSummary {
        main_skill_name: skill_def.name.clone(),
        main_skill_level: effective_level,
        support_count: linked_supports.len(),
        linked_supports,
        is_attack: skill_def.is_attack,
        is_spell: skill_def.is_spell,
        is_dual_wielding,
        average_hit: avg_hit.round(),
        attacks_or_casts_per_sec: (speed * 100.0).round() / 100.0,
        hit_chance_pct: (hit_chance_for(configured_enemy) * 10.0).round() / 10.0,
        crit_chance_pct: (crit_chance_pct * 100.0).round() / 100.0,
        crit_multiplier_pct: crit_multiplier_pct.round(),
        hit_dps: hit_dps.round(),
        pinnacle_boss_dps: pin_hit.round(),
        dot_dps: pin_dot.round(),
        ignite_dps: pin_ignite.round(),
        bleed_dps: pin_bleed.round(),
        poison_dps: pin_poison.round(),
        combined_pinnacle_dps: (pin_hit + pin_dot).round(),
        full_dps: (pin_hit + pin_dot).round(),
    }
}

fn equipped_item<'a>(doc: &'a BuildDocument, slot: &str) -> Option<&'a ParsedItem> {
    doc.active_slots()
        .get(slot)
        .and_then(|id| doc.items.items.get(id))
        .map(|e| &e.parsed)
}

fn is_weapon_item(item: &ParsedItem) -> bool {
    item.physical_damage.is_some()
        || item.attacks_per_second.is_some()
        || item.infer_slot() == Some("Weapon 1")
}

/// Extract local weapon damage, APS, and crit chance — computing from compiled `BaseItemDatabase`
/// + local item mods when a theorycrafted/crafted item text omits pre-computed header stats!
fn extract_weapon_stats(
    w: &ParsedItem,
    data: &GameData,
    primary_type: DamageType,
) -> ([f64; 5], f64, f64) {
    let mut flat = [0.0_f64; 5];
    let base = data.bases.find(&w.base_type).and_then(|b| b.weapon.as_ref());

    if let Some(ref phys) = w.physical_damage {
        flat[0] += (phys.min + phys.max) * 0.5;
    } else if let Some(bw) = base {
        // Compute local weapon physical damage from base + local flat phys + local % inc phys + quality
        let mut local_flat_phys = 0.0;
        let mut local_inc_phys = 0.0;
        for m in &w.mods {
            let lc = m.text.to_ascii_lowercase();
            if lc.contains("increased physical damage") {
                if let Some(v) = first_number(&lc) {
                    local_inc_phys += v;
                }
            } else if lc.starts_with("adds ") && lc.contains("physical damage") && !lc.contains("to spells") {
                if let Some((a, b)) = two_numbers(&lc) {
                    local_flat_phys += (a + b) * 0.5;
                }
            }
        }
        let base_avg = (bw.physical_min + bw.physical_max) * 0.5 + local_flat_phys;
        let qual_mult = 1.0 + (w.quality as f64 / 100.0);
        flat[0] += base_avg * (1.0 + local_inc_phys / 100.0) * qual_mult;
    }

    let ele_idx = match primary_type {
        DamageType::Fire => 1,
        DamageType::Cold => 2,
        DamageType::Lightning => 3,
        _ => 3,
    };
    if !w.elemental_damage.is_empty() {
        for e in &w.elemental_damage {
            flat[ele_idx] += (e.min + e.max) * 0.5;
        }
    } else if w.physical_damage.is_none() {
        // Parse local added elemental/chaos mods when header stats aren't pre-computed
        for m in &w.mods {
            let lc = m.text.to_ascii_lowercase();
            if lc.starts_with("adds ") && !lc.contains("to spells") {
                if let Some((a, b)) = two_numbers(&lc) {
                    let avg = (a + b) * 0.5;
                    if lc.contains("fire damage") {
                        flat[1] += avg;
                    } else if lc.contains("cold damage") {
                        flat[2] += avg;
                    } else if lc.contains("lightning damage") {
                        flat[3] += avg;
                    } else if lc.contains("chaos damage") {
                        flat[4] += avg;
                    }
                }
            }
        }
    }
    if let Some(ref chaos) = w.chaos_damage {
        flat[4] += (chaos.min + chaos.max) * 0.5;
    }

    let aps = if let Some(a) = w.attacks_per_second {
        a
    } else {
        let base_aps = base.map(|b| b.attack_rate_base).unwrap_or(1.2);
        let mut local_ias = 0.0;
        for m in &w.mods {
            let lc = m.text.to_ascii_lowercase();
            if lc.contains("increased attack speed") {
                if let Some(v) = first_number(&lc) {
                    local_ias += v;
                }
            }
        }
        base_aps * (1.0 + local_ias / 100.0)
    };

    let crit = if let Some(c) = w.crit_chance {
        c
    } else {
        let base_crit = base.map(|b| b.crit_chance_base).unwrap_or(5.0);
        let mut local_crit_flat = 0.0;
        for m in &w.mods {
            let lc = m.text.to_ascii_lowercase();
            if lc.contains("to critical hit chance") || lc.contains("to critical strike chance") {
                if let Some(v) = first_number(&lc) {
                    local_crit_flat += v;
                }
            }
        }
        base_crit + local_crit_flat
    };

    (flat, aps, crit)
}

fn first_number(s: &str) -> Option<f64> {
    let tok: String = s
        .chars()
        .skip_while(|c| !c.is_ascii_digit() && *c != '.')
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    tok.parse().ok()
}

fn two_numbers(s: &str) -> Option<(f64, f64)> {
    let mut nums = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() || c == '.' {
            cur.push(c);
        } else if !cur.is_empty() {
            if let Ok(v) = cur.parse::<f64>() {
                nums.push(v);
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        if let Ok(v) = cur.parse::<f64>() {
            nums.push(v);
        }
    }
    if nums.len() >= 2 {
        Some((nums[0], nums[1]))
    } else {
        None
    }
}

fn weapon_flags(w: &ParsedItem, data: &GameData) -> u64 {
    let mut f = 0u64;
    let lc = w.base_type.to_ascii_lowercase();
    if let Some(base) = data.bases.find(&w.base_type) {
        let t = base.item_type.to_ascii_lowercase();
        if t.contains("crossbow") {
            f |= mod_flags::CROSSBOW | mod_flags::TWO_HANDED;
        } else if t.contains("bow") {
            f |= mod_flags::BOW | mod_flags::TWO_HANDED;
        } else if t.contains("quarterstaff") {
            f |= mod_flags::QUARTERSTAFF | mod_flags::TWO_HANDED;
        } else if t.contains("staff") {
            f |= mod_flags::STAFF | mod_flags::TWO_HANDED;
        } else if t.contains("wand") {
            f |= mod_flags::WAND | mod_flags::ONE_HANDED;
        } else if t.contains("mace") {
            f |= mod_flags::MACE;
        } else if t.contains("spear") {
            f |= mod_flags::SPEAR;
        } else if t.contains("sword") {
            f |= mod_flags::SWORD;
        } else if t.contains("axe") {
            f |= mod_flags::AXE;
        }
        if base.tags.iter().any(|tag| tag == "two_hand_weapon" || tag == "twohand") {
            f |= mod_flags::TWO_HANDED;
        } else if base.tags.iter().any(|tag| tag == "one_hand_weapon" || tag == "onehand") {
            f |= mod_flags::ONE_HANDED;
        }
    } else if lc.contains("crossbow") {
        f |= mod_flags::CROSSBOW | mod_flags::TWO_HANDED;
    } else if lc.contains("bow") {
        f |= mod_flags::BOW | mod_flags::TWO_HANDED;
    } else if lc.contains("quarterstaff") {
        f |= mod_flags::QUARTERSTAFF | mod_flags::TWO_HANDED;
    } else if lc.contains("wand") {
        f |= mod_flags::WAND | mod_flags::ONE_HANDED;
    } else if lc.contains("mace") || lc.contains("maul") || lc.contains("hammer") {
        f |= mod_flags::MACE;
    }
    f
}

fn first_damage_skill_in_group(
    group: &SkillGroup,
    data: &GameData,
) -> Option<(SkillDefinition, u32)> {
    for gem in &group.gems {
        if !gem.enabled || gem.is_support {
            continue;
        }
        let found = data
            .skills
            .find_skill(&gem.name_spec)
            .or_else(|| data.skills.find_skill(&gem.skill_id));
        if let Some(def) = found {
            if !def.is_aura_or_buff && !def.is_curse {
                return Some((def.clone(), gem.level.max(1)));
            }
        } else {
            return Some((
                SkillDefinition {
                    id: gem.skill_id.clone(),
                    name: gem.name_spec.clone(),
                    is_attack: true,
                    is_spell: false,
                    is_melee: false,
                    is_projectile: false,
                    is_area: false,
                    is_minion: false,
                    is_totem: false,
                    is_trigger: false,
                    is_aura_or_buff: false,
                    is_curse: false,
                    damage_effectiveness: 1.40,
                    base_cast_time: 1.0,
                    base_crit_chance: 6.0,
                    base_min_damage: 0.0,
                    base_max_damage: 0.0,
                    primary_damage_type: DamageType::Physical,
                    spirit_reservation: 0.0,
                    mana_reservation_pct: 0.0,
                    phys_conversion: 0.0,
                    buff_mods: Vec::new(),
                    levels: Default::default(),
                },
                gem.level.max(1),
            ));
        }
    }
    None
}

fn select_main_skill<'a>(
    doc: &'a BuildDocument,
    data: &GameData,
) -> Option<(&'a SkillGroup, SkillDefinition, u32)> {
    let groups = doc.active_skills();
    if groups.is_empty() {
        return None;
    }

    let preferred_idx = doc.build.main_socket_group.saturating_sub(1);
    let mut order: Vec<usize> = Vec::with_capacity(groups.len());
    if preferred_idx < groups.len() {
        order.push(preferred_idx);
    }
    for i in 0..groups.len() {
        if i != preferred_idx {
            order.push(i);
        }
    }

    for idx in order {
        let group = &groups[idx];
        if !group.enabled {
            continue;
        }
        if let Some((def, lvl)) = first_damage_skill_in_group(group, data) {
            return Some((group, def, lvl));
        }
    }
    None
}

fn dmg_idx(dt: DamageType) -> usize {
    match dt {
        DamageType::Physical => 0,
        DamageType::Fire => 1,
        DamageType::Cold => 2,
        DamageType::Lightning => 3,
        DamageType::Chaos => 4,
    }
}
