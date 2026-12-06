use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// Bitflags scoping when a modifier applies (mirroring PoB2 `ModFlag`).
pub mod mod_flags {
    pub const NONE: u64 = 0;
    pub const ATTACK: u64 = 1 << 0;
    pub const SPELL: u64 = 1 << 1;
    pub const HIT: u64 = 1 << 2;
    pub const DOT: u64 = 1 << 3;
    pub const MELEE: u64 = 1 << 4;
    pub const AREA: u64 = 1 << 5;
    pub const PROJECTILE: u64 = 1 << 6;
    pub const AILMENT: u64 = 1 << 7;
    pub const BOW: u64 = 1 << 8;
    pub const CROSSBOW: u64 = 1 << 9;
    pub const QUARTERSTAFF: u64 = 1 << 10;
    pub const WAND: u64 = 1 << 11;
    pub const STAFF: u64 = 1 << 12;
    pub const MACE: u64 = 1 << 13;
    pub const SPEAR: u64 = 1 << 14;
    pub const SWORD: u64 = 1 << 15;
    pub const AXE: u64 = 1 << 16;
    pub const TWO_HANDED: u64 = 1 << 17;
    pub const ONE_HANDED: u64 = 1 << 18;
    pub const MINION: u64 = 1 << 19;
    pub const TOTEM: u64 = 1 << 20;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModType {
    Base,
    Inc,
    More,
    Flag,
    Override,
}

/// Conditional or dynamic multiplier tags attached to a [`Modifier`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ModTag {
    Condition { var: String, neg: bool },
    Multiplier { var: String },
    PerStat { stat: String, div: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Modifier {
    pub name: String,
    pub mod_type: ModType,
    pub value: f64,
    pub source: String,
    /// Required `mod_flags` bitmask (0 = always matches).
    #[serde(default)]
    pub flags: u64,
    #[serde(default)]
    pub tags: Vec<ModTag>,
}

/// Evaluation context for scoped/conditional/per-stat modifiers.
#[derive(Debug, Clone, Default)]
pub struct CalcContext {
    pub flags: u64,
    pub conditions: HashSet<String>,
    pub multipliers: HashMap<String, f64>,
    pub stats: HashMap<String, f64>,
}

impl CalcContext {
    pub fn set_condition(&mut self, name: &str, active: bool) {
        if active {
            self.conditions.insert(name.to_string());
        } else {
            self.conditions.remove(name);
        }
    }

    pub fn set_multiplier(&mut self, name: &str, value: f64) {
        self.multipliers.insert(name.to_string(), value);
    }

    pub fn set_stat(&mut self, name: &str, value: f64) {
        self.stats.insert(name.to_string(), value);
    }

    /// Evaluate whether `m` applies under this context and return its effective scaled value.
    pub fn eval_modifier(&self, m: &Modifier) -> Option<f64> {
        if m.flags != 0 && (self.flags & m.flags) != m.flags {
            return None;
        }
        let mut scale = 1.0;
        for tag in &m.tags {
            match tag {
                ModTag::Condition { var, neg } => {
                    let active = self.conditions.contains(var);
                    if active == *neg {
                        return None;
                    }
                }
                ModTag::Multiplier { var } => {
                    let mult = self.multipliers.get(var).copied().unwrap_or(0.0);
                    if mult <= 0.0 {
                        return None;
                    }
                    scale *= mult;
                }
                ModTag::PerStat { stat, div } => {
                    if *div <= 0.0 {
                        return None;
                    }
                    let stat_val = self.stats.get(stat).copied().unwrap_or(0.0);
                    let steps = (stat_val / *div).floor();
                    if steps <= 0.0 {
                        return None;
                    }
                    scale *= steps;
                }
            }
        }
        Some(m.value * scale)
    }
}

/// PoB2-style modifier database aggregating Base, Increased, More, Flag, and Override modifiers
/// with full bitflag, condition, multiplier, and per-stat scaling support.
#[derive(Debug, Clone, Default)]
pub struct ModDB {
    entries: HashMap<String, Vec<Modifier>>,
}

impl ModDB {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, modifier: Modifier) {
        self.entries
            .entry(modifier.name.clone())
            .or_default()
            .push(modifier);
    }

    pub fn add_all(&mut self, modifiers: impl IntoIterator<Item = Modifier>) {
        for m in modifiers {
            self.add(m);
        }
    }

    pub fn add_base(&mut self, name: &str, value: f64, source: &str) {
        self.add(Modifier {
            name: name.to_string(),
            mod_type: ModType::Base,
            value,
            source: source.to_string(),
            flags: 0,
            tags: Vec::new(),
        });
    }

    pub fn add_inc(&mut self, name: &str, value: f64, source: &str) {
        self.add(Modifier {
            name: name.to_string(),
            mod_type: ModType::Inc,
            value,
            source: source.to_string(),
            flags: 0,
            tags: Vec::new(),
        });
    }

    pub fn add_more(&mut self, name: &str, value: f64, source: &str) {
        self.add(Modifier {
            name: name.to_string(),
            mod_type: ModType::More,
            value,
            source: source.to_string(),
            flags: 0,
            tags: Vec::new(),
        });
    }

    pub fn add_flag(&mut self, name: &str, source: &str) {
        self.add(Modifier {
            name: name.to_string(),
            mod_type: ModType::Flag,
            value: 1.0,
            source: source.to_string(),
            flags: 0,
            tags: Vec::new(),
        });
    }

    pub fn add_override(&mut self, name: &str, value: f64, source: &str) {
        self.add(Modifier {
            name: name.to_string(),
            mod_type: ModType::Override,
            value,
            source: source.to_string(),
            flags: 0,
            tags: Vec::new(),
        });
    }

    pub fn sum_base_ctx(&self, names: &[&str], ctx: &CalcContext) -> f64 {
        let mut total = 0.0;
        for name in names {
            if let Some(list) = self.entries.get(*name) {
                for m in list {
                    if m.mod_type == ModType::Base {
                        if let Some(v) = ctx.eval_modifier(m) {
                            total += v;
                        }
                    }
                }
            }
        }
        total
    }

    pub fn sum_inc_ctx(&self, names: &[&str], ctx: &CalcContext) -> f64 {
        let mut total = 0.0;
        for name in names {
            if let Some(list) = self.entries.get(*name) {
                for m in list {
                    if m.mod_type == ModType::Inc {
                        if let Some(v) = ctx.eval_modifier(m) {
                            total += v;
                        }
                    }
                }
            }
        }
        total
    }

    pub fn more_multiplier_ctx(&self, names: &[&str], ctx: &CalcContext) -> f64 {
        let mut mult = 1.0;
        for name in names {
            if let Some(list) = self.entries.get(*name) {
                for m in list {
                    if m.mod_type == ModType::More {
                        if let Some(v) = ctx.eval_modifier(m) {
                            mult *= (1.0 + v / 100.0).max(0.0);
                        }
                    }
                }
            }
        }
        mult
    }

    pub fn flag_ctx(&self, name: &str, ctx: &CalcContext) -> bool {
        self.entries
            .get(name)
            .map(|list| {
                list.iter().any(|m| {
                    m.mod_type == ModType::Flag
                        && ctx.eval_modifier(m).map(|v| v != 0.0).unwrap_or(false)
                })
            })
            .unwrap_or(false)
    }

    pub fn override_val_ctx(&self, names: &[&str], ctx: &CalcContext) -> Option<f64> {
        for name in names {
            if let Some(list) = self.entries.get(*name) {
                for m in list.iter().rev() {
                    if m.mod_type == ModType::Override {
                        if let Some(v) = ctx.eval_modifier(m) {
                            return Some(v);
                        }
                    }
                }
            }
        }
        None
    }

    /// Standard PoE stat formula under `ctx`:
    /// `(extra_base + sum_base) * (1 + sum_inc/100) * prod(1 + more/100)`,
    /// short-circuited if an `Override` modifier is present.
    pub fn calc_stat_ctx(&self, names: &[&str], extra_base: f64, ctx: &CalcContext) -> f64 {
        if let Some(ov) = self.override_val_ctx(names, ctx) {
            return ov;
        }
        let base = extra_base + self.sum_base_ctx(names, ctx);
        let inc = (1.0 + self.sum_inc_ctx(names, ctx) / 100.0).max(0.0);
        let more = self.more_multiplier_ctx(names, ctx);
        (base * inc * more).max(0.0)
    }

    // Convenience methods using an empty default context
    pub fn sum_base(&self, names: &[&str]) -> f64 {
        self.sum_base_ctx(names, &CalcContext::default())
    }

    pub fn sum_inc(&self, names: &[&str]) -> f64 {
        self.sum_inc_ctx(names, &CalcContext::default())
    }

    pub fn more_multiplier(&self, names: &[&str]) -> f64 {
        self.more_multiplier_ctx(names, &CalcContext::default())
    }

    pub fn flag(&self, name: &str) -> bool {
        self.flag_ctx(name, &CalcContext::default())
    }

    pub fn calc_stat(&self, names: &[&str], extra_base: f64) -> f64 {
        self.calc_stat_ctx(names, extra_base, &CalcContext::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_base_inc_more_and_override() {
        let mut db = ModDB::new();
        db.add_base("Life", 100.0, "Gear");
        db.add_inc("Life", 50.0, "Tree");
        db.add_more("Life", 20.0, "Buff");
        // (200 + 100) * 1.5 * 1.2 = 540
        assert!((db.calc_stat(&["Life"], 200.0) - 540.0).abs() < 1e-6);

        db.add_override("Life", 1.0, "Chaos Inoculation");
        assert_eq!(db.calc_stat(&["Life"], 200.0), 1.0);
    }

    #[test]
    fn evaluates_flags_conditions_and_per_stat_scaling() {
        let mut db = ModDB::new();
        db.add(Modifier {
            name: "AttackSpeed".into(),
            mod_type: ModType::Inc,
            value: 1.0,
            source: "HoWA".into(),
            flags: mod_flags::ATTACK,
            tags: vec![ModTag::PerStat {
                stat: "Dex".into(),
                div: 25.0,
            }],
        });
        db.add(Modifier {
            name: "Damage".into(),
            mod_type: ModType::More,
            value: 30.0,
            source: "Pain Attunement".into(),
            flags: mod_flags::SPELL,
            tags: vec![ModTag::Condition {
                var: "LowLife".into(),
                neg: false,
            }],
        });

        let mut ctx = CalcContext {
            flags: mod_flags::ATTACK,
            ..Default::default()
        };
        ctx.set_stat("Dex", 250.0);
        // 250 / 25 = 10% increased Attack Speed
        assert_eq!(db.sum_inc_ctx(&["AttackSpeed"], &ctx), 10.0);
        // Spell LowLife mod should not apply to Attack without LowLife
        assert_eq!(db.more_multiplier_ctx(&["Damage"], &ctx), 1.0);

        ctx.flags = mod_flags::SPELL;
        ctx.set_condition("LowLife", true);
        assert!((db.more_multiplier_ctx(&["Damage"], &ctx) - 1.3).abs() < 1e-6);
    }
}
