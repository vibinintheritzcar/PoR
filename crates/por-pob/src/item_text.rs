use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemRarity {
    Normal,
    Magic,
    Rare,
    Unique,
    Relic,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModSource {
    Implicit,
    Explicit,
    Enchant,
    Crafted,
    Fractured,
    Rune,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModLine {
    pub text: String,
    pub source: ModSource,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DamageRange {
    pub min: f64,
    pub max: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ParsedItem {
    pub item_class: Option<String>,
    pub rarity: ItemRarity,
    pub name: String,
    pub base_type: String,
    pub item_level: Option<u32>,
    pub quality: u32,
    pub corrupted: bool,
    pub sockets: Option<String>,
    // Weapon properties (local)
    pub physical_damage: Option<DamageRange>,
    pub elemental_damage: Vec<DamageRange>,
    pub chaos_damage: Option<DamageRange>,
    pub crit_chance: Option<f64>,
    pub attacks_per_second: Option<f64>,
    // Armour / shield / sceptre properties (local)
    pub armour: Option<f64>,
    pub evasion: Option<f64>,
    pub energy_shield: Option<f64>,
    pub block_chance: Option<f64>,
    pub spirit: Option<f64>,
    // Modifiers
    pub mods: Vec<ModLine>,
}

impl ParsedItem {
    /// Human-readable display label (e.g. "Bramble Horn, Dualstring Bow" or "Ingenuity").
    pub fn display_name(&self) -> String {
        if self.name.is_empty() {
            self.base_type.clone()
        } else if self.base_type.is_empty() || self.name == self.base_type {
            self.name.clone()
        } else {
            format!("{}, {}", self.name, self.base_type)
        }
    }

    /// Infer the canonical PoB2 equipment slot name from `Item Class` or `base_type`.
    pub fn infer_slot(&self) -> Option<&'static str> {
        // Check Item Class first (in-game Ctrl+C always provides an authoritative Item Class)
        if let Some(ref class) = self.item_class {
            if let Some(slot) = infer_slot_from_text(&class.to_ascii_lowercase()) {
                return Some(slot);
            }
        }
        infer_slot_from_text(&self.base_type.to_ascii_lowercase())
    }
}

fn has_word(haystack: &str, word: &str) -> bool {
    haystack
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| w == word)
}

fn infer_slot_from_text(s: &str) -> Option<&'static str> {
    if s.contains("helmet")
        || has_word(s, "helm")
        || has_word(s, "hood")
        || s.contains("circlet")
        || has_word(s, "crown")
        || has_word(s, "mask")
        || has_word(s, "cap")
        || s.contains("tiara")
    {
        return Some("Helmet");
    }
    if s.contains("body armour")
        || s.contains("plate")
        || has_word(s, "vest")
        || has_word(s, "robe")
        || has_word(s, "coat")
        || s.contains("jacket")
        || has_word(s, "garb")
        || s.contains("cuirass")
        || s.contains("mantle")
        || s.contains("regalia")
        || s.contains("raiment")
        || s.contains("brigandine")
        || s.contains("hauberk")
    {
        return Some("Body Armour");
    }
    if s.contains("gloves")
        || s.contains("gauntlets")
        || s.contains("mitts")
        || s.contains("bracers")
        || s.contains("wraps")
        || s.contains("cuffs")
    {
        return Some("Gloves");
    }
    if s.contains("boots")
        || s.contains("greaves")
        || s.contains("shoes")
        || s.contains("sandals")
        || s.contains("slippers")
        || s.contains("sabatons")
        || s.contains("leggings")
    {
        return Some("Boots");
    }
    if s.contains("amulet") || s.contains("talisman") {
        return Some("Amulet");
    }
    if has_word(s, "ring") || has_word(s, "rings") {
        return Some("Ring 1");
    }
    if has_word(s, "belt") || has_word(s, "belts") || has_word(s, "sash") || has_word(s, "obi") {
        return Some("Belt");
    }
    if s.contains("quiver")
        || s.contains("shield")
        || s.contains("buckler")
        || has_word(s, "focus")
        || has_word(s, "foci")
    {
        return Some("Weapon 2");
    }
    if s.contains("charm") {
        return Some("Charm 1");
    }
    if s.contains("flask") {
        return Some("Flask 1");
    }
    if s.contains("jewel") {
        return Some("Jewel");
    }
    if s.contains("bow")
        || s.contains("crossbow")
        || s.contains("quarterstaff")
        || s.contains("staff")
        || s.contains("staves")
        || s.contains("wand")
        || s.contains("sceptre")
        || s.contains("mace")
        || has_word(s, "axe")
        || has_word(s, "axes")
        || s.contains("sword")
        || s.contains("spear")
        || s.contains("dagger")
        || s.contains("claw")
        || s.contains("flail")
        || has_word(s, "club")
        || s.contains("hammer")
        || has_word(s, "maul")
    {
        return Some("Weapon 1");
    }
    None
}

/// Parse either a PoB XML `<Item>` text block or an in-game PoE2 Ctrl+C copied item.
pub fn parse_item_text(raw: &str) -> ParsedItem {
    let mut item = ParsedItem::default();

    let lines: Vec<&str> = raw
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();

    if lines.is_empty() {
        return item;
    }

    // Detect if this is an in-game Ctrl+C item (uses `--------` separators)
    // vs PoB XML item format (uses `Implicits: N`).
    let has_dashes = lines.iter().any(|l| l.starts_with("--------"));
    let mut header_lines: Vec<String> = Vec::new();
    let mut in_header = true;
    let mut implicits_expected: Option<usize> = None;
    let mut implicits_read: usize = 0;
    let mut in_requirements = false;

    for &line in &lines {
        if line.starts_with("--------") {
            in_header = false;
            in_requirements = false;
            continue;
        }

        if let Some(rest) = line.strip_prefix("Item Class:") {
            item.item_class = Some(rest.trim().to_string());
            continue;
        }

        if let Some(rest) = line.strip_prefix("Rarity:") {
            item.rarity = match rest.trim().to_ascii_uppercase().as_str() {
                "NORMAL" => ItemRarity::Normal,
                "MAGIC" => ItemRarity::Magic,
                "RARE" => ItemRarity::Rare,
                "UNIQUE" => ItemRarity::Unique,
                "RELIC" => ItemRarity::Relic,
                _ => ItemRarity::Unknown,
            };
            continue;
        }

        if line == "Requirements:" {
            in_requirements = true;
            in_header = false;
            continue;
        }
        if in_requirements {
            // Skip requirement lines like "Level: 72", "Dex: 145", "Int: 80"
            if line.starts_with("Level:")
                || line.starts_with("Str:")
                || line.starts_with("Dex:")
                || line.starts_with("Int:")
                || line.starts_with("Strength:")
                || line.starts_with("Dexterity:")
                || line.starts_with("Intelligence:")
            {
                continue;
            } else {
                in_requirements = false;
            }
        }

        // Metadata / property lines
        if let Some(rest) = line.strip_prefix("Item Level:") {
            in_header = false;
            item.item_level = parse_first_u32(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Quality:") {
            in_header = false;
            item.quality = parse_first_u32(rest).unwrap_or(0);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Sockets:") {
            in_header = false;
            item.sockets = Some(rest.trim().to_string());
            continue;
        }
        if let Some(rest) = line.strip_prefix("Implicits:") {
            in_header = false;
            implicits_expected = parse_first_u32(rest).map(|n| n as usize);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Physical Damage:") {
            in_header = false;
            item.physical_damage = parse_damage_range(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Elemental Damage:") {
            in_header = false;
            for part in rest.split(',') {
                if let Some(r) = parse_damage_range(part) {
                    item.elemental_damage.push(r);
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Chaos Damage:") {
            in_header = false;
            item.chaos_damage = parse_damage_range(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Critical Hit Chance:")
            .or_else(|| line.strip_prefix("Critical Strike Chance:"))
        {
            in_header = false;
            item.crit_chance = parse_first_f64(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Attacks per Second:") {
            in_header = false;
            item.attacks_per_second = parse_first_f64(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Armour:") {
            in_header = false;
            item.armour = parse_first_f64(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Evasion Rating:")
            .or_else(|| line.strip_prefix("Evasion:"))
        {
            in_header = false;
            item.evasion = parse_first_f64(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Energy Shield:") {
            in_header = false;
            item.energy_shield = parse_first_f64(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Block chance:")
            .or_else(|| line.strip_prefix("Chance to Block:"))
        {
            in_header = false;
            item.block_chance = parse_first_f64(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("Spirit:") {
            in_header = false;
            item.spirit = parse_first_f64(rest);
            continue;
        }
        if line == "Corrupted" {
            in_header = false;
            item.corrupted = true;
            continue;
        }
        if line.starts_with("Unique ID:")
            || line.starts_with("LevelReq:")
            || line.starts_with("Crafted:")
            || line.starts_with("Prefix:")
            || line.starts_with("Suffix:")
            || line.starts_with("ArmourBasePercentile:")
            || line.starts_with("EvasionBasePercentile:")
            || line.starts_with("EnergyShieldBasePercentile:")
            || line.starts_with("Variant:")
            || line.starts_with("Selected Variant:")
            || line.starts_with("Has Alt Variant:")
            || line.starts_with("League:")
            || line.starts_with("Weapon Range:")
            || line.starts_with("Reload Time:")
            || line.starts_with("Note:")
            || line.starts_with("Place into an allocated")
            || line.starts_with("Right click to")
        {
            in_header = false;
            continue;
        }

        // Capture item name & base type from the header block
        if in_header && header_lines.len() < 2 {
            header_lines.push(line.to_string());
            if !has_dashes
                && matches!(item.rarity, ItemRarity::Normal | ItemRarity::Magic)
                && header_lines.len() == 1
            {
                in_header = false;
            }
            continue;
        }

        // Otherwise, this is a modifier line!
        let (clean_text, explicit_source) = strip_mod_tags(line);
        if clean_text.is_empty() {
            continue;
        }

        let source = if let Some(src) = explicit_source {
            src
        } else if let Some(exp) = implicits_expected {
            if implicits_read < exp {
                implicits_read += 1;
                ModSource::Implicit
            } else {
                ModSource::Explicit
            }
        } else {
            ModSource::Explicit
        };

        item.mods.push(ModLine {
            text: clean_text,
            source,
        });
    }

    match header_lines.len() {
        0 => {}
        1 => {
            item.name = header_lines[0].clone();
            item.base_type = header_lines[0].clone();
        }
        _ => {
            item.name = header_lines[0].clone();
            item.base_type = header_lines[1].clone();
        }
    }

    item
}

fn strip_mod_tags(line: &str) -> (String, Option<ModSource>) {
    let mut s = line.trim().to_string();
    let mut source = None;

    // Strip PoB `{tag}` prefixes like `{crafted}`, `{rune}`, `{fractured}`, `{enchant}`, `{variant:...}`, `{tags:...}`, `{range:...}`
    while s.starts_with('{') {
        if let Some(end) = s.find('}') {
            let tag = &s[1..end];
            match tag {
                "crafted" => source = Some(ModSource::Crafted),
                "rune" => source = Some(ModSource::Rune),
                "fractured" => source = Some(ModSource::Fractured),
                "enchant" => source = Some(ModSource::Enchant),
                "implicit" => source = Some(ModSource::Implicit),
                _ => {}
            }
            s = s[end + 1..].trim_start().to_string();
        } else {
            break;
        }
    }

    // Strip in-game Ctrl+C suffixes like `(implicit)`, `(rune)`, `(enchant)`, `(crafted)`, `(fractured)`
    for (suffix, src) in [
        ("(implicit)", ModSource::Implicit),
        ("(rune)", ModSource::Rune),
        ("(enchant)", ModSource::Enchant),
        ("(crafted)", ModSource::Crafted),
        ("(fractured)", ModSource::Fractured),
        ("(desecrated)", ModSource::Explicit),
    ] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            source = Some(src);
            s = stripped.trim_end().to_string();
        }
    }

    (s, source)
}

fn parse_first_u32(s: &str) -> Option<u32> {
    let digits: String = s
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

fn parse_first_f64(s: &str) -> Option<f64> {
    let token: String = s
        .chars()
        .skip_while(|c| !c.is_ascii_digit() && *c != '.')
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    token.parse().ok()
}

fn parse_damage_range(s: &str) -> Option<DamageRange> {
    let cleaned = s.split('(').next()?.trim();
    let mut parts = cleaned.split('-');
    let min = parts.next()?.trim().parse::<f64>().ok()?;
    let max = parts.next()?.trim().parse::<f64>().ok()?;
    Some(DamageRange { min, max })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ingame_ctrl_c_bow() {
        let raw = r#"Item Class: Bows
Rarity: Rare
Bramble Horn
Dualstring Bow
--------
Quality: +20% (augmented)
Physical Damage: 165-310 (augmented)
Elemental Damage: 45-92 (augmented)
Critical Hit Chance: 7.50% (augmented)
Attacks per Second: 1.48 (augmented)
--------
Requirements:
Level: 78
Dex: 212
--------
Sockets: S S
--------
Item Level: 82
--------
Bow Attacks fire an additional Arrow (implicit)
--------
+40% increased Physical Damage (rune)
--------
142% increased Physical Damage
Adds 24 to 48 Physical Damage
Adds 45 to 92 Lightning Damage
22% increased Attack Speed
+2.50% to Critical Hit Chance
+4 to Level of all Projectile Skills
"#;
        let item = parse_item_text(raw);
        assert_eq!(item.rarity, ItemRarity::Rare);
        assert_eq!(item.name, "Bramble Horn");
        assert_eq!(item.base_type, "Dualstring Bow");
        assert_eq!(item.quality, 20);
        assert_eq!(item.infer_slot(), Some("Weapon 1"));
        assert_eq!(
            item.physical_damage,
            Some(DamageRange {
                min: 165.0,
                max: 310.0
            })
        );
        assert_eq!(item.attacks_per_second, Some(1.48));
        assert_eq!(item.crit_chance, Some(7.5));
        assert!(item.mods.iter().any(|m| m.source == ModSource::Implicit));
        assert!(item.mods.iter().any(|m| m.source == ModSource::Rune));
        assert_eq!(item.mods.len(), 8);
    }

    #[test]
    fn parses_pob_xml_item() {
        let raw = r#"Rarity: RARE
Storm Ward
Vile Robe
Energy Shield: 380
Quality: 20
Sockets: S S
Item Level: 81
Implicits: 1
{rune}+12% to all Elemental Resistances
+112 to maximum Life
+42% to Fire Resistance
+38% to Cold Resistance
+29% to Chaos Resistance
+45 to Spirit
"#;
        let item = parse_item_text(raw);
        assert_eq!(item.name, "Storm Ward");
        assert_eq!(item.base_type, "Vile Robe");
        assert_eq!(item.energy_shield, Some(380.0));
        assert_eq!(item.infer_slot(), Some("Body Armour"));
        assert_eq!(item.mods.len(), 6);
        assert_eq!(item.mods[0].source, ModSource::Rune);
    }
}
