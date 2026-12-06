//! Display-oriented view of a build's equipment and skill gems, with item art resolved
//! from the RePoE [`ArtIndex`]. Shared by the Discord bot and the web UI so both show
//! exactly the same items and images.

use por_data::{ArtIndex, ArtRef, GameData, ItemArtQuery};
use por_pob::{BuildDocument, ItemRarity, ModSource, ParsedItem};
use serde::{Deserialize, Serialize};

/// Canonical PoB2 slot display order.
pub const SLOT_ORDER: &[&str] = &[
    "Weapon 1",
    "Weapon 2",
    "Weapon 1 Swap",
    "Weapon 2 Swap",
    "Helmet",
    "Body Armour",
    "Gloves",
    "Boots",
    "Amulet",
    "Ring 1",
    "Ring 2",
    "Ring 3",
    "Belt",
    "Flask 1",
    "Flask 2",
    "Charm 1",
    "Charm 2",
    "Charm 3",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemView {
    pub name: String,
    pub base_type: String,
    pub display_name: String,
    pub rarity: ItemRarity,
    pub item_class: Option<String>,
    pub item_level: Option<u32>,
    pub quality: u32,
    pub corrupted: bool,
    pub implicits: Vec<String>,
    pub explicits: Vec<String>,
    pub art: Option<ArtRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GearSlot {
    pub slot: String,
    pub item_id: u32,
    pub item: ItemView,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GemView {
    pub name: String,
    pub level: u32,
    pub quality: u32,
    pub enabled: bool,
    pub is_support: bool,
    pub icon: Option<ArtRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillGroupView {
    pub label: String,
    pub slot: Option<String>,
    pub enabled: bool,
    pub gems: Vec<GemView>,
}

/// Resolve the artwork for a parsed item.
pub fn item_art(art: &ArtIndex, item: &ParsedItem) -> Option<ArtRef> {
    art.resolve(ItemArtQuery {
        name: &item.name,
        base_type: &item.base_type,
        is_unique: matches!(item.rarity, ItemRarity::Unique | ItemRarity::Relic),
    })
}

/// Build a display view of a parsed item (with art).
pub fn item_view(art: &ArtIndex, item: &ParsedItem) -> ItemView {
    let mut implicits = Vec::new();
    let mut explicits = Vec::new();
    for m in &item.mods {
        match m.source {
            ModSource::Implicit | ModSource::Enchant | ModSource::Rune => {
                implicits.push(m.text.clone())
            }
            _ => explicits.push(m.text.clone()),
        }
    }
    ItemView {
        name: item.name.clone(),
        base_type: item.base_type.clone(),
        display_name: item.display_name(),
        rarity: item.rarity,
        item_class: item.item_class.clone(),
        item_level: item.item_level,
        quality: item.quality,
        corrupted: item.corrupted,
        implicits,
        explicits,
        art: item_art(art, item),
    }
}

/// Equipped items in the active item set (plus socketed jewels), in canonical slot order.
pub fn equipped_gear(doc: &BuildDocument, data: &GameData) -> Vec<GearSlot> {
    let mut out: Vec<GearSlot> = doc
        .active_slots()
        .iter()
        .filter(|(_, id)| **id != 0)
        .filter_map(|(slot, id)| {
            let entry = doc.items.items.get(id)?;
            if entry.parsed.name.is_empty() && entry.parsed.base_type.is_empty() {
                return None;
            }
            Some(GearSlot {
                slot: slot.clone(),
                item_id: *id,
                item: item_view(&data.art, &entry.parsed),
            })
        })
        .collect();

    if let Some(spec) = doc.active_tree_spec() {
        for (node_id, item_id) in &spec.sockets {
            if *item_id == 0 {
                continue;
            }
            if let Some(entry) = doc.items.items.get(item_id) {
                out.push(GearSlot {
                    slot: format!("Jewel {node_id}"),
                    item_id: *item_id,
                    item: item_view(&data.art, &entry.parsed),
                });
            }
        }
    }

    out.sort_by_key(|g| slot_rank(&g.slot));
    out
}

/// Find the main-hand weapon (or failing that, the body armour / first item) with art —
/// handy as a single "hero" image for a build card.
pub fn hero_item(gear: &[GearSlot]) -> Option<&GearSlot> {
    ["Weapon 1", "Body Armour", "Helmet", "Weapon 2"]
        .iter()
        .find_map(|s| gear.iter().find(|g| g.slot == *s && g.item.art.is_some()))
        .or_else(|| gear.iter().find(|g| g.item.art.is_some()))
}

/// Active skill groups with gem icons.
pub fn skill_groups(doc: &BuildDocument, data: &GameData) -> Vec<SkillGroupView> {
    doc.active_skills()
        .iter()
        .filter(|g| !g.gems.is_empty())
        .map(|g| SkillGroupView {
            label: g.label.clone(),
            slot: g.slot.clone(),
            enabled: g.enabled,
            gems: g
                .gems
                .iter()
                .map(|gem| GemView {
                    name: gem.name_spec.clone(),
                    level: gem.level,
                    quality: gem.quality,
                    enabled: gem.enabled,
                    is_support: gem.is_support,
                    icon: data.art.gem_icon(&gem.name_spec),
                })
                .collect(),
        })
        .collect()
}

fn slot_rank(slot: &str) -> (usize, String) {
    let idx = SLOT_ORDER
        .iter()
        .position(|s| s.eq_ignore_ascii_case(slot))
        .unwrap_or(SLOT_ORDER.len());
    (idx, slot.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use por_pob::parse_item_text;

    #[test]
    fn resolves_art_for_parsed_items() {
        let data = GameData::builtin();
        let unique = parse_item_text(
            "Item Class: Amulets\nRarity: Unique\nAstramentis\nStellar Amulet\n--------\n+100 to all Attributes",
        );
        let v = item_view(&data.art, &unique);
        let art = v.art.expect("unique art");
        assert_eq!(art.source, por_data::ArtSource::Unique);
        assert!(art.art.ends_with("Astramentis"));

        let rare = parse_item_text(
            "Item Class: Bows\nRarity: Rare\nBramble Horn\nDualstring Bow\n--------\nAdds 10 to 20 Physical Damage",
        );
        let art = item_view(&data.art, &rare).art.expect("base art");
        assert_eq!(art.matched_name, "Dualstring Bow");
        assert_eq!((art.width, art.height), (2, 4));
    }
}
