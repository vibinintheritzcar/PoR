use por_data::{EnemyProfile, GameData};
use por_pob::BuildDocument;
use serde::{Deserialize, Serialize};

use crate::mod_db::{CalcContext, ModDB};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResistSummary {
    pub fire: f64,
    pub fire_max: f64,
    pub fire_overcap: f64,
    pub cold: f64,
    pub cold_max: f64,
    pub cold_overcap: f64,
    pub lightning: f64,
    pub lightning_max: f64,
    pub lightning_overcap: f64,
    pub chaos: f64,
    pub chaos_max: f64,
    pub chaos_overcap: f64,
    pub chaos_immune: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MaxHitSummary {
    pub physical: f64,
    pub fire: f64,
    pub cold: f64,
    pub lightning: f64,
    pub chaos: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReservationEntry {
    pub skill_name: String,
    pub spirit_reserved: f64,
    pub mana_reserved_pct: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DefenceSummary {
    pub strength: f64,
    pub dexterity: f64,
    pub intelligence: f64,
    pub life: f64,
    pub energy_shield: f64,
    pub mana: f64,
    pub spirit_total: f64,
    pub spirit_reserved: f64,
    pub spirit_unreserved: f64,
    pub mana_reserved_pct: f64,
    pub reservations: Vec<ReservationEntry>,
    pub armour: f64,
    pub evasion: f64,
    pub deflection_rating: f64,
    pub evade_chance: f64,
    pub block_chance: f64,
    pub spell_block_chance: f64,
    pub phys_damage_reduction_pct: f64,
    pub life_regen_per_sec: f64,
    pub es_regen_per_sec: f64,
    pub mana_regen_per_sec: f64,
    pub life_recoup_pct: f64,
    pub movement_speed_mod_pct: f64,
    pub resists: ResistSummary,
    pub max_hit: MaxHitSummary,
    pub total_ehp: f64,
    pub mind_over_matter: bool,
    pub mom_pct: f64,
    pub eldritch_battery: bool,
    pub iron_reflexes: bool,
    pub blood_magic: bool,
    pub freeze_immune: bool,
    pub corrupted_blood_immune: bool,
    pub bleed_immune: bool,
    pub stun_immune: bool,
    pub shock_immune: bool,
    pub ignite_immune: bool,
}

/// Compute PoE2 character defences, Spirit/Aura reservations, Damage Shifting,
/// Deflection, Regen/Recoup, Max Hit, and True EHP.
pub fn compute_defences(
    doc: &BuildDocument,
    data: &GameData,
    db: &ModDB,
    ctx: &mut CalcContext,
    enemy: &EnemyProfile,
) -> DefenceSummary {
    let class_info = data.tree.class_info(&doc.build.class_name);
    let level = doc.build.level.max(1) as f64;

    // 1. Attributes (populate into `ctx` for downstream PerStat scaling like HoWA / Archmage!)
    let strength = db.calc_stat_ctx(&["Str"], class_info.base_str, ctx).floor();
    let dexterity = db.calc_stat_ctx(&["Dex"], class_info.base_dex, ctx).floor();
    let intelligence = db.calc_stat_ctx(&["Int"], class_info.base_int, ctx).floor();
    ctx.set_stat("Str", strength);
    ctx.set_stat("Dex", dexterity);
    ctx.set_stat("Int", intelligence);

    // 2. PoE2 core resource formulas:
    // Life: 28 + 12 * level + 2 * Str
    // Mana: 34 + 4 * level + 2 * Int
    // Spirit: 100 base from campaign bosses (Acts 1-6) when level >= 60
    let base_life = 28.0 + 12.0 * level + 2.0 * strength;
    let base_mana = 34.0 + 4.0 * level + 2.0 * intelligence;
    let base_spirit = if level >= 60.0 {
        100.0
    } else if level >= 35.0 {
        60.0
    } else if level >= 12.0 {
        30.0
    } else {
        0.0
    };

    let eldritch_battery = db.flag_ctx("EldritchBattery", ctx);
    let blood_magic = db.flag_ctx("BloodMagic", ctx);
    let iron_reflexes = db.flag_ctx("IronReflexes", ctx);

    let life = db.calc_stat_ctx(&["Life"], base_life, ctx).floor();
    let raw_es = db.calc_stat_ctx(&["EnergyShield"], 0.0, ctx).floor();
    let (energy_shield, eb_mana_bonus) = if eldritch_battery {
        (0.0, raw_es)
    } else {
        (raw_es, 0.0)
    };
    let mana = if blood_magic {
        0.0
    } else {
        (db.calc_stat_ctx(&["Mana"], base_mana, ctx) + eb_mana_bonus).floor()
    };
    let spirit_total = db.calc_stat_ctx(&["Spirit"], base_spirit, ctx).floor();

    ctx.set_stat("Life", life);
    ctx.set_stat("EnergyShield", energy_shield);
    ctx.set_stat("Mana", mana);
    ctx.set_stat("Spirit", spirit_total);

    // 3. Spirit & Aura reservation breakdown (using compiled per-level spiritReservationFlat!)
    let spirit_eff = (1.0 + db.sum_inc_ctx(&["SpiritReservationEfficiency"], ctx) / 100.0).max(0.1);
    let mana_eff = (1.0 + db.sum_inc_ctx(&["ManaReservationEfficiency"], ctx) / 100.0).max(0.1);
    let mut reservations = Vec::new();
    let mut spirit_reserved = 0.0;
    let mut mana_reserved_pct = 0.0;

    for group in doc.active_skills() {
        if !group.enabled {
            continue;
        }
        let mut group_spirit_base = 0.0;
        let mut group_mana_pct = 0.0;
        let mut primary_buff_name: Option<String> = None;
        let mut support_spirit_flat = 0.0;
        let mut support_spirit_mult = 1.0;

        for gem in &group.gems {
            if !gem.enabled {
                continue;
            }
            if gem.is_support {
                let sup = data
                    .skills
                    .find_support(&gem.name_spec)
                    .or_else(|| data.skills.find_support(&gem.skill_id));
                if let Some(sup) = sup {
                    support_spirit_flat += sup.spirit_reservation_flat;
                    support_spirit_mult *= sup.spirit_cost_multiplier;
                }
            } else {
                let skill = data
                    .skills
                    .find_skill(&gem.name_spec)
                    .or_else(|| data.skills.find_skill(&gem.skill_id));
                if let Some(skill) = skill {
                    let level_spirit = skill
                        .level_data(gem.level.max(1))
                        .map(|ld| ld.spirit_reservation_flat)
                        .filter(|&v| v > 0.0)
                        .unwrap_or(skill.spirit_reservation);
                    if level_spirit > 0.0 || skill.mana_reservation_pct > 0.0 {
                        group_spirit_base += level_spirit;
                        group_mana_pct += skill.mana_reservation_pct;
                        primary_buff_name = Some(skill.name.clone());
                    }
                }
            }
        }

        if let Some(name) = primary_buff_name {
            let eff_spirit =
                ((group_spirit_base * support_spirit_mult) / spirit_eff + support_spirit_flat)
                    .round();
            let eff_mana = group_mana_pct / mana_eff;
            spirit_reserved += eff_spirit;
            mana_reserved_pct += eff_mana;
            reservations.push(ReservationEntry {
                skill_name: name,
                spirit_reserved: eff_spirit,
                mana_reserved_pct: eff_mana,
            });
        }
    }
    let spirit_unreserved = spirit_total - spirit_reserved;

    // 4. Resistances (PoE2 endgame campaign penalty: -60% Ele at level >= 60, -30% at 35..60)
    let ele_penalty = if level >= 60.0 {
        -60.0
    } else if level >= 35.0 {
        -30.0
    } else {
        0.0
    };

    let chaos_immune = db.flag_ctx("ChaosInoculation", ctx);
    let calc_res = |key: &str, max_key: &str, penalty: f64| -> (f64, f64, f64) {
        let cap = (75.0 + db.sum_base_ctx(&[max_key], ctx)).clamp(0.0, 90.0);
        let uncapped = penalty + db.sum_base_ctx(&[key], ctx);
        let capped = uncapped.min(cap);
        let overcap = (uncapped - cap).max(0.0);
        (capped, cap, overcap)
    };

    let (fire, fire_max, fire_overcap) = calc_res("FireResist", "FireResistMax", ele_penalty);
    let (cold, cold_max, cold_overcap) = calc_res("ColdResist", "ColdResistMax", ele_penalty);
    let (lightning, lightning_max, lightning_overcap) =
        calc_res("LightningResist", "LightningResistMax", ele_penalty);
    let (chaos, chaos_max, chaos_overcap) = if chaos_immune {
        (100.0, 100.0, 0.0)
    } else {
        calc_res("ChaosResist", "ChaosResistMax", 0.0)
    };

    let resists = ResistSummary {
        fire,
        fire_max,
        fire_overcap,
        cold,
        cold_max,
        cold_overcap,
        lightning,
        lightning_max,
        lightning_overcap,
        chaos,
        chaos_max,
        chaos_overcap,
        chaos_immune,
    };

    // 5. Armour, Evasion (Iron Reflexes converts Evasion -> Armour), Deflection Rating, Block
    let raw_evasion = db.calc_stat_ctx(&["Evasion"], 0.0, ctx).floor();
    let (armour, evasion) = if iron_reflexes {
        let combined = db.calc_stat_ctx(&["Armour"], raw_evasion, ctx).floor();
        (combined, 0.0)
    } else {
        (db.calc_stat_ctx(&["Armour"], 0.0, ctx).floor(), raw_evasion)
    };

    let deflection_base = db.sum_base_ctx(&["DeflectionRating"], ctx)
        + evasion * (db.sum_base_ctx(&["EvasionGainAsDeflection"], ctx) / 100.0)
        + armour * (db.sum_base_ctx(&["ArmourGainAsDeflection"], ctx) / 100.0);
    let deflection_rating = db
        .calc_stat_ctx(&["DeflectionRating"], deflection_base - db.sum_base_ctx(&["DeflectionRating"], ctx), ctx)
        .floor();

    let block_chance = db.calc_stat_ctx(&["BlockChance"], 0.0, ctx).clamp(0.0, 75.0);
    let spell_block_chance = db
        .calc_stat_ctx(&["SpellBlockChance"], 0.0, ctx)
        .clamp(0.0, 75.0);

    // Physical Damage Reduction + Physical Damage Taken As Elemental/Chaos Shifting
    let shift_fire = (db.sum_base_ctx(&["PhysicalDamageTakenAsFire"], ctx) / 100.0).clamp(0.0, 1.0);
    let shift_cold = (db.sum_base_ctx(&["PhysicalDamageTakenAsCold"], ctx) / 100.0).clamp(0.0, 1.0);
    let shift_light =
        (db.sum_base_ctx(&["PhysicalDamageTakenAsLightning"], ctx) / 100.0).clamp(0.0, 1.0);
    let shift_chaos =
        (db.sum_base_ctx(&["PhysicalDamageTakenAsChaos"], ctx) / 100.0).clamp(0.0, 1.0);
    let total_shift = (shift_fire + shift_cold + shift_light + shift_chaos).min(1.0);
    let shift_norm = if shift_fire + shift_cold + shift_light + shift_chaos > 1.0 {
        1.0 / (shift_fire + shift_cold + shift_light + shift_chaos)
    } else {
        1.0
    };
    let sf = shift_fire * shift_norm;
    let sc = shift_cold * shift_norm;
    let sl = shift_light * shift_norm;
    let sch = shift_chaos * shift_norm;
    let phys_remain = (1.0 - total_shift).max(0.0);

    let flat_pdr = (db.sum_base_ctx(&["PhysicalDamageReduction"], ctx) / 100.0).clamp(0.0, 0.90);
    let armour_dr_std = if armour > 0.0 && enemy.hit_damage_phys * phys_remain > 0.0 {
        armour / (armour + 10.0 * enemy.hit_damage_phys * phys_remain)
    } else {
        0.0
    };
    let total_pdr_std = (armour_dr_std + flat_pdr).min(0.90);

    // Evasion chance against enemy accuracy
    let evade_chance = if evasion > 0.0 {
        let denom = enemy.enemy_accuracy + (evasion / 4.0).powf(0.9);
        let hit_chance = (enemy.enemy_accuracy / denom).clamp(0.05, 0.95);
        ((1.0 - hit_chance) * 100.0).clamp(0.0, 95.0)
    } else {
        0.0
    };

    // 6. Regen, Recoup, Movement Speed
    let life_regen_base = db.sum_base_ctx(&["LifeRegen"], ctx)
        + life * (db.sum_base_ctx(&["LifeRegenPercent"], ctx) / 100.0);
    let life_regen_total =
        life_regen_base * (1.0 + db.sum_inc_ctx(&["LifeRegen"], ctx) / 100.0).max(0.0);
    let zealots_oath = db.flag_ctx("ZealotsOath", ctx);
    let es_regen_base = db.sum_base_ctx(&["EnergyShieldRegen"], ctx)
        + energy_shield * (db.sum_base_ctx(&["EnergyShieldRegenPercent"], ctx) / 100.0);
    let (life_regen_per_sec, es_regen_per_sec) = if zealots_oath {
        (0.0, (es_regen_base + life_regen_total).round())
    } else {
        (life_regen_total.round(), es_regen_base.round())
    };
    let mana_regen_base = mana * 0.04
        + db.sum_base_ctx(&["ManaRegen"], ctx)
        + mana * (db.sum_base_ctx(&["ManaRegenPercent"], ctx) / 100.0);
    let mana_regen_per_sec =
        (mana_regen_base * (1.0 + db.sum_inc_ctx(&["ManaRegen"], ctx) / 100.0).max(0.0)).round();
    let life_recoup_pct = db.sum_base_ctx(&["LifeRecoup"], ctx);
    let movement_speed_mod_pct = db.sum_inc_ctx(&["MovementSpeed"], ctx);

    // 7. Effective hit pool (Life + ES + partial/full Mind Over Matter Mana)
    let mom_pct = db
        .sum_base_ctx(&["DamageTakenFromManaBeforeLife"], ctx)
        .clamp(0.0, 100.0);
    let mind_over_matter = mom_pct > 0.0 || db.flag_ctx("MindOverMatter", ctx);
    let unreserved_mana = mana * (1.0 - (mana_reserved_pct / 100.0).clamp(0.0, 1.0));
    let mom_pool = if mom_pct > 0.0 && unreserved_mana > 0.0 {
        let frac = mom_pct / 100.0;
        if frac >= 0.999 {
            unreserved_mana
        } else {
            // Life can only be protected up to `life * frac / (1 - frac)` before life hits 0
            unreserved_mana.min(life * (frac / (1.0 - frac)))
        }
    } else {
        0.0
    };
    let raw_pool = life + energy_shield + mom_pool;

    // Exact Physical Max Hit (accounting for Damage Shifting + PoE2 Armour + Flat PDR)
    let phys_max_hit = solve_phys_max_hit(
        raw_pool,
        armour,
        flat_pdr,
        phys_remain,
        sf,
        sc,
        sl,
        sch,
        fire,
        cold,
        lightning,
        if chaos_immune { 100.0 } else { chaos },
    );
    let fire_max_hit = max_hit_for_res(raw_pool, fire);
    let cold_max_hit = max_hit_for_res(raw_pool, cold);
    let lightning_max_hit = max_hit_for_res(raw_pool, lightning);
    let chaos_max_hit = if chaos_immune {
        f64::INFINITY
    } else {
        // In PoE2, Chaos damage deals double damage to Energy Shield unless CI
        let chaos_pool = life + (energy_shield * 0.5) + mom_pool;
        max_hit_for_res(chaos_pool, chaos)
    };

    let max_hit = MaxHitSummary {
        physical: phys_max_hit.round(),
        fire: fire_max_hit.round(),
        cold: cold_max_hit.round(),
        lightning: lightning_max_hit.round(),
        chaos: if chaos_max_hit.is_infinite() {
            f64::INFINITY
        } else {
            chaos_max_hit.round()
        },
    };

    // 8. True EHP: weighted damage taken across Phys/Fire/Cold/Light/Chaos + Avoidance + Deflection
    let phys_eff_mult = phys_remain * (1.0 - total_pdr_std).max(0.10)
        + sf * (1.0 - fire / 100.0).max(0.10)
        + sc * (1.0 - cold / 100.0).max(0.10)
        + sl * (1.0 - lightning / 100.0).max(0.10)
        + sch * if chaos_immune { 0.0 } else { (1.0 - chaos / 100.0).max(0.10) };
    let fire_mult = (1.0 - fire / 100.0).max(0.10);
    let cold_mult = (1.0 - cold / 100.0).max(0.10);
    let light_mult = (1.0 - lightning / 100.0).max(0.10);
    let chaos_mult = if chaos_immune {
        0.0
    } else {
        (1.0 - chaos / 100.0).max(0.10)
    };

    let weighted_dmg_taken = 0.30 * phys_eff_mult
        + 0.20 * fire_mult
        + 0.20 * cold_mult
        + 0.20 * light_mult
        + 0.10 * chaos_mult;

    // Deflection reduces hit damage by 40% when triggered (`deflection / (deflection + enemy_acc)`)
    let deflect_chance = if deflection_rating > 0.0 {
        (deflection_rating / (deflection_rating + enemy.enemy_accuracy * 1.5)).clamp(0.0, 0.75)
    } else {
        0.0
    };
    let deflect_mult = 1.0 - deflect_chance * 0.40;

    let evade_coverage = if db.flag_ctx("Acrobatics", ctx) {
        1.0
    } else {
        0.65
    };
    let avg_block = 0.65 * (block_chance / 100.0) + 0.35 * (spell_block_chance / 100.0);
    let hit_pass_through = (1.0 - (evade_chance / 100.0) * evade_coverage) * (1.0 - avg_block);
    let avoidance_mult = (1.0 / (hit_pass_through * deflect_mult).max(0.08)).min(10.0);

    let total_ehp = (raw_pool / weighted_dmg_taken.max(0.05) * avoidance_mult).round();

    DefenceSummary {
        strength,
        dexterity,
        intelligence,
        life,
        energy_shield,
        mana,
        spirit_total,
        spirit_reserved,
        spirit_unreserved,
        mana_reserved_pct,
        reservations,
        armour,
        evasion,
        deflection_rating,
        evade_chance,
        block_chance,
        spell_block_chance,
        phys_damage_reduction_pct: total_pdr_std * 100.0,
        life_regen_per_sec,
        es_regen_per_sec,
        mana_regen_per_sec,
        life_recoup_pct,
        movement_speed_mod_pct,
        resists,
        max_hit,
        total_ehp,
        mind_over_matter,
        mom_pct,
        eldritch_battery,
        iron_reflexes,
        blood_magic,
        freeze_immune: db.flag_ctx("FreezeImmune", ctx),
        corrupted_blood_immune: db.flag_ctx("CorruptedBloodImmune", ctx),
        bleed_immune: db.flag_ctx("BleedImmune", ctx),
        stun_immune: db.flag_ctx("StunImmune", ctx),
        shock_immune: db.flag_ctx("ShockImmune", ctx),
        ignite_immune: db.flag_ctx("IgniteImmune", ctx),
    }
}

fn max_hit_for_res(pool: f64, res_pct: f64) -> f64 {
    let mult = (1.0 - res_pct / 100.0).max(0.10);
    pool / mult
}

/// Binary search for exact PoE2 Physical Max Hit under Damage Shifting + Armour + Flat PDR.
#[allow(clippy::too_many_arguments)]
fn solve_phys_max_hit(
    pool: f64,
    armour: f64,
    flat_pdr: f64,
    phys_remain: f64,
    sf: f64,
    sc: f64,
    sl: f64,
    sch: f64,
    fire_res: f64,
    cold_res: f64,
    light_res: f64,
    chaos_res: f64,
) -> f64 {
    if pool <= 0.0 {
        return 0.0;
    }
    let mut lo = pool;
    let mut hi = pool * 12.0 + armour;
    for _ in 0..36 {
        let mid = 0.5 * (lo + hi);
        let phys_part = mid * phys_remain;
        let dr = if phys_part > 0.0 {
            ((armour / (armour + 10.0 * phys_part)) + flat_pdr).min(0.90)
        } else {
            0.0
        };
        let taken = phys_part * (1.0 - dr)
            + mid * sf * (1.0 - fire_res / 100.0).max(0.10)
            + mid * sc * (1.0 - cold_res / 100.0).max(0.10)
            + mid * sl * (1.0 - light_res / 100.0).max(0.10)
            + mid * sch * (1.0 - chaos_res / 100.0).max(0.0);
        if taken < pool {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}
