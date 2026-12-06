use std::sync::OnceLock;

use regex::Regex;

use crate::mod_db::{ModTag, ModType, Modifier, mod_flags};

struct Patterns {
    // Suffix / scope strippers
    per_stat: Regex,
    per_charge: Regex,
    while_cond: Regex,
    with_weapon: Regex,
    // Core patterns
    flat_stat: Regex,
    inc_or_more: Regex,
    adds_damage: Regex,
    single_res: Regex,
    dual_res: Regex,
    all_ele_res: Regex,
    max_single_res: Regex,
    max_all_ele_res: Regex,
    penetration: Regex,
    crit_chance_flat: Regex,
    crit_multi_flat: Regex,
    skill_levels: Regex,
    pdr: Regex,
    block_flat: Regex,
    conversion: Regex,
    gain_as_extra: Regex,
    mom_pct: Regex,
    phys_taken_as: Regex,
    recoup: Regex,
    regen_flat: Regex,
    regen_pct: Regex,
    leech_pct: Regex,
    deflection_gain: Regex,
    ailment_chance: Regex,
    max_charges: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        per_stat: Regex::new(
            r"(?i)^(.+?)\s+per\s+(\d+(?:\.\d+)?)\s+(Strength|Dexterity|Intelligence|maximum\s+Mana|maximum\s+Life|maximum\s+Energy\s+Shield|Spirit)$",
        )
        .unwrap(),
        per_charge: Regex::new(
            r"(?i)^(.+?)\s+per\s+(Power|Frenzy|Endurance)\s+Charge$",
        )
        .unwrap(),
        while_cond: Regex::new(
            r"(?i)^(.+?)\s+(?:while\s+(on\s+Full\s+Life|on\s+Low\s+Life|holding\s+a\s+Shield|Dual\s+Wielding)|if\s+you(?:'ve|\s+have)\s+(Crit(?:ically\s+Hit)?\s+Recently|Killed\s+Recently))$",
        )
        .unwrap(),
        with_weapon: Regex::new(
            r"(?i)^(.+?)\s+with\s+(Bows|Crossbows|Quarterstaves|Wands|Staves|Maces|Spears|Swords|Axes|Two\s+Handed\s+(?:Melee\s+)?Weapons|One\s+Handed\s+(?:Melee\s+)?Weapons|Attack\s+Skills|Attacks|Spells)$",
        )
        .unwrap(),
        flat_stat: Regex::new(
            r"(?i)^\+?(-?\d+(?:\.\d+)?)\s+to\s+(maximum\s+)?(Life|Mana|Energy Shield|Spirit|Armour|Evasion Rating|Evasion|Deflection Rating|Accuracy Rating|Strength|Dexterity|Intelligence|all Attributes)$",
        )
        .unwrap(),
        inc_or_more: Regex::new(
            r"(?i)^\+?(\d+(?:\.\d+)?)%\s+(increased|reduced|more|less)\s+(.+)$",
        )
        .unwrap(),
        adds_damage: Regex::new(
            r"(?i)^Adds\s+(\d+(?:\.\d+)?)\s+to\s+(\d+(?:\.\d+)?)\s+(Physical|Fire|Cold|Lightning|Chaos)\s+Damage(?:\s+to\s+(Attacks|Spells))?$",
        )
        .unwrap(),
        single_res: Regex::new(
            r"(?i)^\+?(-?\d+(?:\.\d+)?)%\s+to\s+(Fire|Cold|Lightning|Chaos)\s+Resistance$",
        )
        .unwrap(),
        dual_res: Regex::new(
            r"(?i)^\+?(-?\d+(?:\.\d+)?)%\s+to\s+(Fire|Cold|Lightning|Chaos)\s+and\s+(Fire|Cold|Lightning|Chaos)\s+Resistances$",
        )
        .unwrap(),
        all_ele_res: Regex::new(
            r"(?i)^\+?(-?\d+(?:\.\d+)?)%\s+to\s+all\s+Elemental\s+Resistances$",
        )
        .unwrap(),
        max_single_res: Regex::new(
            r"(?i)^\+?(-?\d+(?:\.\d+)?)%\s+to\s+maximum\s+(Fire|Cold|Lightning|Chaos)\s+Resistance$",
        )
        .unwrap(),
        max_all_ele_res: Regex::new(
            r"(?i)^\+?(-?\d+(?:\.\d+)?)%\s+to\s+all\s+maximum\s+Elemental\s+Resistances$",
        )
        .unwrap(),
        penetration: Regex::new(
            r"(?i)^Damage\s+Penetrates\s+(\d+(?:\.\d+)?)%\s+(Fire|Cold|Lightning|Elemental)\s+Resistances?$",
        )
        .unwrap(),
        crit_chance_flat: Regex::new(
            r"(?i)^\+?(-?\d+(?:\.\d+)?)%\s+to\s+Critical\s+(?:Hit|Strike)\s+Chance$",
        )
        .unwrap(),
        crit_multi_flat: Regex::new(
            r"(?i)^\+?(-?\d+(?:\.\d+)?)%\s+to\s+(?:Critical\s+Damage\s+Bonus|Critical\s+Strike\s+Multiplier)$",
        )
        .unwrap(),
        skill_levels: Regex::new(
            r"(?i)^\+(\d+)\s+to\s+Level\s+of\s+all\s+(.+?)\s+Skills?$",
        )
        .unwrap(),
        pdr: Regex::new(
            r"(?i)^(\d+(?:\.\d+)?)%\s+additional\s+Physical\s+Damage\s+Reduction$",
        )
        .unwrap(),
        block_flat: Regex::new(
            r"(?i)^\+?(\d+(?:\.\d+)?)%\s+(?:Chance\s+to\s+Block(?:\s+Spell\s+Damage)?|to\s+(?:Spell\s+)?Block\s+Chance)$",
        )
        .unwrap(),
        conversion: Regex::new(
            r"(?i)^(\d+(?:\.\d+)?)%\s+of\s+(Physical|Lightning|Cold|Fire)\s+Damage\s+Converted\s+to\s+(Fire|Cold|Lightning|Chaos)\s+Damage$",
        )
        .unwrap(),
        gain_as_extra: Regex::new(
            r"(?i)^Gain\s+(\d+(?:\.\d+)?)%\s+of\s+(?:(Physical|Fire|Cold|Lightning|Elemental)\s+)?Damage\s+as\s+Extra\s+(Fire|Cold|Lightning|Chaos|Physical)\s+Damage$",
        )
        .unwrap(),
        mom_pct: Regex::new(
            r"(?i)^(\d+(?:\.\d+)?)%\s+of\s+Damage\s+is\s+taken\s+from\s+Mana\s+before\s+Life$",
        )
        .unwrap(),
        phys_taken_as: Regex::new(
            r"(?i)^(\d+(?:\.\d+)?)%\s+of\s+Physical\s+Damage\s+(?:from\s+Hits\s+)?taken\s+as\s+(Fire|Cold|Lightning|Chaos)\s+Damage$",
        )
        .unwrap(),
        recoup: Regex::new(
            r"(?i)^(\d+(?:\.\d+)?)%\s+of\s+Damage\s+taken\s+Recouped\s+as\s+(Life|Mana|Energy\s+Shield)$",
        )
        .unwrap(),
        regen_flat: Regex::new(
            r"(?i)^Regenerate\s+(\d+(?:\.\d+)?)\s+(Life|Mana|Energy\s+Shield)\s+per\s+second$",
        )
        .unwrap(),
        regen_pct: Regex::new(
            r"(?i)^Regenerate\s+(\d+(?:\.\d+)?)%\s+of\s+(?:maximum\s+)?(Life|Mana|Energy\s+Shield)\s+per\s+second$",
        )
        .unwrap(),
        leech_pct: Regex::new(
            r"(?i)^(\d+(?:\.\d+)?)%\s+of\s+(?:Physical\s+)?(?:Attack\s+)?Damage\s+Leeched\s+as\s+(Life|Mana)$",
        )
        .unwrap(),
        deflection_gain: Regex::new(
            r"(?i)^Gain\s+Deflection\s+Rating\s+equal\s+to\s+(\d+(?:\.\d+)?)%\s+of\s+(Evasion\s+Rating|Armour)$",
        )
        .unwrap(),
        ailment_chance: Regex::new(
            r"(?i)^(\d+(?:\.\d+)?)%\s+(?:increased\s+)?chance\s+to\s+(Ignite|Bleed|Poison|Shock|Freeze)$",
        )
        .unwrap(),
        max_charges: Regex::new(
            r"(?i)^\+(\d+)\s+to\s+Maximum\s+(Power|Frenzy|Endurance)\s+Charges?$",
        )
        .unwrap(),
    })
}

/// Parse a single PoE2 modifier line into zero or more structured [`Modifier`]s,
/// extracting weapon/skill flags, conditions, charge multipliers, and per-stat scaling.
pub fn parse_mod_line(line: &str, source: &str) -> Vec<Modifier> {
    let mut text = line.trim().to_string();
    if text.is_empty() {
        return Vec::new();
    }

    let p = patterns();
    let mut extra_flags: u64 = 0;
    let mut extra_tags: Vec<ModTag> = Vec::new();

    // Peel off trailing qualifiers iteratively: `per N Stat`, `per Charge`, `while ...`, `with <Weapon>`
    loop {
        let mut changed = false;
        if let Some(c) = p.per_stat.captures(&text) {
            let core = c[1].trim().to_string();
            let div = c[2].parse::<f64>().unwrap_or(1.0);
            let stat = match c[3].to_ascii_lowercase().as_str() {
                "strength" => "Str",
                "dexterity" => "Dex",
                "intelligence" => "Int",
                "spirit" => "Spirit",
                s if s.contains("mana") => "Mana",
                s if s.contains("life") => "Life",
                _ => "EnergyShield",
            };
            extra_tags.push(ModTag::PerStat {
                stat: stat.to_string(),
                div,
            });
            text = core;
            changed = true;
        } else if let Some(c) = p.per_charge.captures(&text) {
            let core = c[1].trim().to_string();
            let var = format!("{}Charge", capitalize(&c[2]));
            extra_tags.push(ModTag::Multiplier { var });
            text = core;
            changed = true;
        } else if let Some(c) = p.while_cond.captures(&text) {
            let core = c[1].trim().to_string();
            let cond_raw = c
                .get(2)
                .or_else(|| c.get(3))
                .map(|m| m.as_str().to_ascii_lowercase())
                .unwrap_or_default();
            let cond_var = if cond_raw.contains("full life") {
                "FullLife"
            } else if cond_raw.contains("low life") {
                "LowLife"
            } else if cond_raw.contains("shield") {
                "UsingShield"
            } else if cond_raw.contains("dual") {
                "DualWielding"
            } else if cond_raw.contains("crit") {
                "CritRecently"
            } else {
                "KilledRecently"
            };
            extra_tags.push(ModTag::Condition {
                var: cond_var.to_string(),
                neg: false,
            });
            text = core;
            changed = true;
        } else if let Some(c) = p.with_weapon.captures(&text) {
            let core = c[1].trim().to_string();
            let w = c[2].to_ascii_lowercase();
            let flag = if w.contains("crossbow") {
                mod_flags::CROSSBOW
            } else if w.contains("bow") {
                mod_flags::BOW
            } else if w.contains("quartersta") {
                mod_flags::QUARTERSTAFF
            } else if w.contains("wand") {
                mod_flags::WAND
            } else if w.contains("stave") {
                mod_flags::STAFF
            } else if w.contains("mace") {
                mod_flags::MACE
            } else if w.contains("spear") {
                mod_flags::SPEAR
            } else if w.contains("sword") {
                mod_flags::SWORD
            } else if w.contains("axe") {
                mod_flags::AXE
            } else if w.contains("two handed") {
                mod_flags::TWO_HANDED
            } else if w.contains("one handed") {
                mod_flags::ONE_HANDED
            } else if w.contains("spell") {
                mod_flags::SPELL
            } else {
                mod_flags::ATTACK
            };
            extra_flags |= flag;
            text = core;
            changed = true;
        }
        if !changed {
            break;
        }
    }

    let mut mods = parse_core_mod(&text, source, p);
    for m in &mut mods {
        m.flags |= extra_flags;
        m.tags.extend(extra_tags.iter().cloned());
    }
    mods
}

fn parse_core_mod(text: &str, source: &str, p: &Patterns) -> Vec<Modifier> {
    let mut out = Vec::new();
    let lower = text.to_ascii_lowercase();

    // Keystones & Immunity flags
    if lower.contains("maximum life becomes 1") {
        out.push(Modifier {
            name: "Life".into(),
            mod_type: ModType::Override,
            value: 1.0,
            source: source.into(),
            flags: 0,
            tags: Vec::new(),
        });
        out.push(flag("ChaosInoculation", source));
        return out;
    }
    if lower.contains("immune to chaos damage") {
        out.push(flag("ChaosInoculation", source));
        return out;
    }
    if lower.contains("all damage is taken from mana before life") {
        out.push(flag("MindOverMatter", source));
        out.push(base("DamageTakenFromManaBeforeLife", 100.0, source));
        return out;
    }
    if lower.contains("converts all energy shield to mana") {
        out.push(flag("EldritchBattery", source));
        return out;
    }
    if lower.contains("converts all evasion rating to armour") {
        out.push(flag("IronReflexes", source));
        return out;
    }
    if lower.contains("removes all mana") && lower.contains("life instead of mana") {
        out.push(flag("BloodMagic", source));
        return out;
    }
    if lower.contains("excess life recovery from regeneration is applied to energy shield") {
        out.push(flag("ZealotsOath", source));
        return out;
    }
    if lower.contains("deal no non-fire damage") {
        out.push(flag("AvatarOfFire", source));
        return out;
    }
    if lower.contains("your hits can't be evaded") || lower.contains("hits cannot be evaded") {
        out.push(flag("CannotBeEvaded", source));
        return out;
    }
    if lower.contains("never deal critical") {
        out.push(flag("NeverCrit", source));
        return out;
    }
    if lower.contains("cannot be frozen")
        || lower.contains("immune to freeze")
        || lower.contains("avoid being frozen")
    {
        out.push(flag("FreezeImmune", source));
        return out;
    }
    if lower.contains("corrupted blood cannot be inflicted") {
        out.push(flag("CorruptedBloodImmune", source));
        return out;
    }
    if lower.contains("cannot be bleeding") || lower.contains("immune to bleed") {
        out.push(flag("BleedImmune", source));
        return out;
    }
    if lower.contains("cannot be stunned") || lower.contains("immune to stun") {
        out.push(flag("StunImmune", source));
        return out;
    }
    if lower.contains("cannot be shocked") || lower.contains("immune to shock") {
        out.push(flag("ShockImmune", source));
        return out;
    }
    if lower.contains("cannot be ignited") || lower.contains("immune to ignite") {
        out.push(flag("IgniteImmune", source));
        return out;
    }
    if lower.contains("cannot be poisoned") || lower.contains("immune to poison") {
        out.push(flag("PoisonImmune", source));
        return out;
    }
    if lower.contains("immune to elemental ailments")
        || lower.contains("cannot be inflicted with elemental ailments")
    {
        out.push(flag("FreezeImmune", source));
        out.push(flag("ShockImmune", source));
        out.push(flag("IgniteImmune", source));
        return out;
    }

    // Partial Mind over Matter
    if let Some(c) = p.mom_pct.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            out.push(base("DamageTakenFromManaBeforeLife", v, source));
            return out;
        }
    }

    // Damage Conversion
    if let Some(c) = p.conversion.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let from = capitalize(&c[2]);
            let to = capitalize(&c[3]);
            out.push(base(&format!("{from}DamageConvertTo{to}"), v, source));
            return out;
        }
    }

    // Gain as Extra Damage
    if let Some(c) = p.gain_as_extra.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let from = c
                .get(2)
                .map(|m| capitalize(m.as_str()))
                .unwrap_or_else(|| "All".to_string());
            let to = capitalize(&c[3]);
            if from == "All" {
                for src_type in ["Physical", "Fire", "Cold", "Lightning"] {
                    out.push(base(&format!("{src_type}DamageGainAs{to}"), v, source));
                }
            } else if from == "Elemental" {
                for src_type in ["Fire", "Cold", "Lightning"] {
                    out.push(base(&format!("{src_type}DamageGainAs{to}"), v, source));
                }
            } else {
                out.push(base(&format!("{from}DamageGainAs{to}"), v, source));
            }
            return out;
        }
    }

    // Physical Damage taken as Element/Chaos
    if let Some(c) = p.phys_taken_as.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let to = capitalize(&c[2]);
            out.push(base(&format!("PhysicalDamageTakenAs{to}"), v, source));
            return out;
        }
    }

    // Damage Recoup
    if let Some(c) = p.recoup.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let key = match c[2].to_ascii_lowercase().as_str() {
                "life" => "LifeRecoup",
                "mana" => "ManaRecoup",
                _ => "EnergyShieldRecoup",
            };
            out.push(base(key, v, source));
            return out;
        }
    }

    // Regen (flat & %)
    if let Some(c) = p.regen_flat.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let key = match c[2].to_ascii_lowercase().as_str() {
                "life" => "LifeRegen",
                "mana" => "ManaRegen",
                _ => "EnergyShieldRegen",
            };
            out.push(base(key, v, source));
            return out;
        }
    }
    if let Some(c) = p.regen_pct.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let key = match c[2].to_ascii_lowercase().as_str() {
                "life" => "LifeRegenPercent",
                "mana" => "ManaRegenPercent",
                _ => "EnergyShieldRegenPercent",
            };
            out.push(base(key, v, source));
            return out;
        }
    }

    // Leech
    if let Some(c) = p.leech_pct.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let key = if c[2].eq_ignore_ascii_case("life") {
                "LifeLeech"
            } else {
                "ManaLeech"
            };
            out.push(base(key, v, source));
            return out;
        }
    }

    // Deflection Rating from Evasion/Armour (PoE2 0.3+)
    if let Some(c) = p.deflection_gain.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let key = if c[2].to_ascii_lowercase().contains("evasion") {
                "EvasionGainAsDeflection"
            } else {
                "ArmourGainAsDeflection"
            };
            out.push(base(key, v, source));
            return out;
        }
    }

    // Ailment chance
    if let Some(c) = p.ailment_chance.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let ail = capitalize(&c[2]);
            out.push(base(&format!("{ail}Chance"), v, source));
            return out;
        }
    }

    // Max Charges
    if let Some(c) = p.max_charges.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let ch = capitalize(&c[2]);
            out.push(base(&format!("{ch}ChargesMax"), v, source));
            return out;
        }
    }

    // All elemental resistances
    if let Some(c) = p.all_ele_res.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            for r in ["FireResist", "ColdResist", "LightningResist"] {
                out.push(base(r, v, source));
            }
            return out;
        }
    }

    // Dual resistance
    if let Some(c) = p.dual_res.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            out.push(base(res_key(&c[2]), v, source));
            out.push(base(res_key(&c[3]), v, source));
            return out;
        }
    }

    // Single resistance
    if let Some(c) = p.single_res.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            out.push(base(res_key(&c[2]), v, source));
            return out;
        }
    }

    // Max all elemental resistances
    if let Some(c) = p.max_all_ele_res.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            for r in ["FireResistMax", "ColdResistMax", "LightningResistMax"] {
                out.push(base(r, v, source));
            }
            return out;
        }
    }

    // Max single resistance
    if let Some(c) = p.max_single_res.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let key = match c[2].to_ascii_lowercase().as_str() {
                "fire" => "FireResistMax",
                "cold" => "ColdResistMax",
                "lightning" => "LightningResistMax",
                _ => "ChaosResistMax",
            };
            out.push(base(key, v, source));
            return out;
        }
    }

    // Flat stats
    if let Some(c) = p.flat_stat.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            match c[3].to_ascii_lowercase().as_str() {
                "life" => out.push(base("Life", v, source)),
                "mana" => out.push(base("Mana", v, source)),
                "energy shield" => out.push(base("EnergyShield", v, source)),
                "spirit" => out.push(base("Spirit", v, source)),
                "armour" => out.push(base("Armour", v, source)),
                "evasion rating" | "evasion" => out.push(base("Evasion", v, source)),
                "deflection rating" => out.push(base("DeflectionRating", v, source)),
                "accuracy rating" => out.push(base("Accuracy", v, source)),
                "strength" => out.push(base("Str", v, source)),
                "dexterity" => out.push(base("Dex", v, source)),
                "intelligence" => out.push(base("Int", v, source)),
                "all attributes" => {
                    out.push(base("Str", v, source));
                    out.push(base("Dex", v, source));
                    out.push(base("Int", v, source));
                }
                _ => {}
            }
            return out;
        }
    }

    // Adds X to Y <Type> Damage
    if let Some(c) = p.adds_damage.captures(text) {
        if let (Ok(min), Ok(max)) = (c[1].parse::<f64>(), c[2].parse::<f64>()) {
            let avg = (min + max) * 0.5;
            let scope = match c.get(4).map(|m| m.as_str().to_ascii_lowercase()).as_deref() {
                Some("attacks") => "Attack",
                Some("spells") => "Spell",
                _ => "Global",
            };
            let dmg_type = capitalize(&c[3]);
            out.push(base(&format!("Added{scope}{dmg_type}Avg"), avg, source));
            return out;
        }
    }

    // Penetration
    if let Some(c) = p.penetration.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            match c[2].to_ascii_lowercase().as_str() {
                "fire" => out.push(base("FirePenetration", v, source)),
                "cold" => out.push(base("ColdPenetration", v, source)),
                "lightning" => out.push(base("LightningPenetration", v, source)),
                "elemental" => {
                    out.push(base("FirePenetration", v, source));
                    out.push(base("ColdPenetration", v, source));
                    out.push(base("LightningPenetration", v, source));
                }
                _ => {}
            }
            return out;
        }
    }

    // Flat crit chance & crit damage bonus
    if let Some(c) = p.crit_chance_flat.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            out.push(base("CritChanceBase", v, source));
            return out;
        }
    }
    if let Some(c) = p.crit_multi_flat.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            out.push(base("CritMultiplier", v, source));
            return out;
        }
    }

    // +N to Level of all ... Skills
    if let Some(c) = p.skill_levels.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let scope = c[2].to_ascii_lowercase();
            let flags = if scope.contains("projectile") {
                mod_flags::PROJECTILE
            } else if scope.contains("melee") {
                mod_flags::MELEE
            } else if scope.contains("spell") {
                mod_flags::SPELL
            } else if scope.contains("minion") {
                mod_flags::MINION
            } else {
                0
            };
            out.push(Modifier {
                name: "SkillGemLevel".into(),
                mod_type: ModType::Base,
                value: v,
                source: source.into(),
                flags,
                tags: Vec::new(),
            });
            return out;
        }
    }

    // Additional Physical Damage Reduction
    if let Some(c) = p.pdr.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            out.push(base("PhysicalDamageReduction", v, source));
            return out;
        }
    }

    // Flat Block / Spell Block Chance
    if let Some(c) = p.block_flat.captures(text) {
        if let Ok(v) = c[1].parse::<f64>() {
            let key = if lower.contains("spell") {
                "SpellBlockChance"
            } else {
                "BlockChance"
            };
            out.push(base(key, v, source));
            return out;
        }
    }

    // X% increased / reduced / more / less <Target>
    if let Some(c) = p.inc_or_more.captures(text) {
        if let Ok(raw_v) = c[1].parse::<f64>() {
            let (mod_type, val) = match c[2].to_ascii_lowercase().as_str() {
                "increased" => (ModType::Inc, raw_v),
                "reduced" => (ModType::Inc, -raw_v),
                "more" => (ModType::More, raw_v),
                "less" => (ModType::More, -raw_v),
                _ => return out,
            };
            let target = c[3].trim().to_ascii_lowercase();
            let mapped: &[&str] = match target.as_str() {
                "maximum life" | "life" => &["Life"],
                "maximum mana" | "mana" => &["Mana"],
                "maximum energy shield" | "energy shield" => &["EnergyShield"],
                "spirit" => &["Spirit"],
                "armour" | "global armour" => &["Armour"],
                "evasion rating" | "evasion" | "global evasion rating" => &["Evasion"],
                "global energy shield" => &["EnergyShield"],
                "armour, evasion and energy shield" | "global armour, evasion and energy shield" => {
                    &["Armour", "Evasion", "EnergyShield"]
                }
                "deflection rating" => &["DeflectionRating"],
                "armour and evasion" | "armour and evasion rating" => &["Armour", "Evasion"],
                "evasion and energy shield" | "evasion rating and energy shield" => {
                    &["Evasion", "EnergyShield"]
                }
                "armour and energy shield" => &["Armour", "EnergyShield"],
                "defences" | "global defences" => &["Armour", "Evasion", "EnergyShield"],
                "block chance" | "chance to block" => &["BlockChance"],
                "accuracy rating" | "accuracy" => &["Accuracy"],
                "movement speed" => &["MovementSpeed"],
                "strength" => &["Str"],
                "dexterity" => &["Dex"],
                "intelligence" => &["Int"],
                "attributes" => &["Str", "Dex", "Int"],
                "damage" | "global damage" => &["Damage"],
                "physical damage" => &["PhysicalDamage"],
                "fire damage" => &["FireDamage"],
                "cold damage" => &["ColdDamage"],
                "lightning damage" => &["LightningDamage"],
                "chaos damage" => &["ChaosDamage"],
                "elemental damage"
                | "elemental damage with attack skills"
                | "elemental damage with attacks" => &["ElementalDamage"],
                "attack damage" => &["AttackDamage"],
                "spell damage" => &["SpellDamage"],
                "projectile damage" => &["ProjectileDamage"],
                "melee damage" => &["MeleeDamage"],
                "area damage" => &["AreaDamage"],
                "minion damage" => &["MinionDamage"],
                "minion attack and cast speed" => &["MinionSpeed"],
                "totem damage" => &["TotemDamage"],
                "damage over time" => &["DotDamage"],
                "attack speed" => &["AttackSpeed"],
                "cast speed" => &["CastSpeed"],
                "attack and cast speed" | "skill speed" => &["AttackSpeed", "CastSpeed"],
                "critical hit chance"
                | "critical strike chance"
                | "critical hit chance for spells"
                | "critical strike chance for spells"
                | "global critical strike chance" => &["CritChance"],
                "critical damage bonus" | "critical strike multiplier" => &["CritMultiplier"],
                "magnitude of ignites you inflict" | "ignite magnitude" => &["IgniteMagnitude"],
                "magnitude of bleeding you inflict" | "bleed magnitude" => &["BleedMagnitude"],
                "magnitude of poison you inflict" | "poison magnitude" => &["PoisonMagnitude"],
                "magnitude of ailments you inflict" | "magnitude of damaging ailments you inflict" => {
                    &["IgniteMagnitude", "BleedMagnitude", "PoisonMagnitude"]
                }
                "magnitude of shock you inflict" | "shock magnitude" => &["ShockMagnitude"],
                "spirit reservation efficiency" => &["SpiritReservationEfficiency"],
                "mana reservation efficiency" => &["ManaReservationEfficiency"],
                "life regeneration rate" => &["LifeRegen"],
                "mana regeneration rate" => &["ManaRegen"],
                _ => &[],
            };
            for &name in mapped {
                out.push(Modifier {
                    name: name.to_string(),
                    mod_type,
                    value: val,
                    source: source.to_string(),
                    flags: 0,
                    tags: Vec::new(),
                });
            }
        }
    }

    out
}

fn base(name: &str, value: f64, source: &str) -> Modifier {
    Modifier {
        name: name.to_string(),
        mod_type: ModType::Base,
        value,
        source: source.to_string(),
        flags: 0,
        tags: Vec::new(),
    }
}

fn flag(name: &str, source: &str) -> Modifier {
    Modifier {
        name: name.to_string(),
        mod_type: ModType::Flag,
        value: 1.0,
        source: source.to_string(),
        flags: 0,
        tags: Vec::new(),
    }
}

fn res_key(elem: &str) -> &'static str {
    match elem.to_ascii_lowercase().as_str() {
        "fire" => "FireResist",
        "cold" => "ColdResist",
        "lightning" => "LightningResist",
        _ => "ChaosResist",
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => {
            first.to_uppercase().collect::<String>() + &chars.as_str().to_ascii_lowercase()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_poe2_mod_lines() {
        let m1 = parse_mod_line("+112 to maximum Life", "Body Armour");
        assert_eq!(m1.len(), 1);
        assert_eq!(m1[0].name, "Life");
        assert_eq!(m1[0].value, 112.0);

        let m2 = parse_mod_line("+15% to all Elemental Resistances", "Amulet");
        assert_eq!(m2.len(), 3);

        let m3 = parse_mod_line("25% more Elemental Damage", "Support");
        assert_eq!(m3[0].mod_type, ModType::More);
        assert_eq!(m3[0].name, "ElementalDamage");

        let m4 = parse_mod_line("Corrupted Blood cannot be inflicted on you", "Jewel");
        assert_eq!(m4[0].mod_type, ModType::Flag);
        assert_eq!(m4[0].name, "CorruptedBloodImmune");
    }

    #[test]
    fn parses_advanced_poe2_mods_conversion_extra_per_stat_and_conditions() {
        let conv = parse_mod_line("40% of Physical Damage Converted to Lightning Damage", "Skill");
        assert_eq!(conv[0].name, "PhysicalDamageConvertToLightning");
        assert_eq!(conv[0].value, 40.0);

        let arch = parse_mod_line(
            "Gain 8% of Damage as Extra Lightning Damage per 100 maximum Mana",
            "Archmage",
        );
        assert_eq!(arch.len(), 4);
        assert_eq!(arch[0].name, "PhysicalDamageGainAsLightning");
        assert_eq!(
            arch[0].tags,
            vec![ModTag::PerStat {
                stat: "Mana".into(),
                div: 100.0
            }]
        );

        let howa = parse_mod_line(
            "Adds 1 to 10 Lightning Damage to Attacks per 10 Intelligence",
            "HoWA",
        );
        assert_eq!(howa[0].name, "AddedAttackLightningAvg");
        assert!((howa[0].value - 5.5).abs() < 1e-6);
        assert_eq!(
            howa[0].tags,
            vec![ModTag::PerStat {
                stat: "Int".into(),
                div: 10.0
            }]
        );

        let bow_mod = parse_mod_line("30% increased Damage with Bows", "Tree");
        assert_eq!(bow_mod[0].flags, mod_flags::BOW);

        let shift = parse_mod_line("15% of Physical Damage from Hits taken as Fire Damage", "Helm");
        assert_eq!(shift[0].name, "PhysicalDamageTakenAsFire");
        assert_eq!(shift[0].value, 15.0);
    }
}
