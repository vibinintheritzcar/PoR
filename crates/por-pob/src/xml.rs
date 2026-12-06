use std::collections::BTreeMap;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use serde::{Deserialize, Serialize};

use crate::PobError;
use crate::item_text::{ParsedItem, parse_item_text};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BuildDocument {
    pub build: BuildInfo,
    pub tree: TreeSection,
    pub items: ItemsSection,
    pub skills: SkillsSection,
    pub config: ConfigSection,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BuildInfo {
    pub class_name: String,
    pub ascendancy_name: String,
    pub level: u32,
    pub main_socket_group: usize,
    pub view_mode: String,
    pub character_name: Option<String>,
    /// Pre-computed `<PlayerStat stat="..." value="..."/>` values embedded in the PoB2 XML.
    /// Used as a golden oracle to validate our pure-Rust calculation engine.
    pub player_stats: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TreeSection {
    pub active_spec: usize,
    pub specs: Vec<TreeSpec>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TreeSpec {
    pub title: String,
    pub tree_version: String,
    pub class_id: u32,
    pub ascendancy_id: u32,
    pub nodes: Vec<u32>,
    pub weapon_set_1_nodes: Vec<u32>,
    pub weapon_set_2_nodes: Vec<u32>,
    /// Jewel sockets: passive node ID -> item ID.
    pub sockets: BTreeMap<u32, u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ItemsSection {
    pub active_item_set: u32,
    pub items: BTreeMap<u32, ItemEntry>,
    pub item_sets: Vec<ItemSet>,
    /// Fallback top-level slots when PoB omits `<ItemSet>`.
    pub slots: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemEntry {
    pub id: u32,
    pub raw_text: String,
    pub parsed: ParsedItem,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ItemSet {
    pub id: u32,
    pub title: String,
    pub slots: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillsSection {
    pub active_skill_set: u32,
    pub skill_sets: Vec<SkillSet>,
    /// Direct `<Skill>` elements when not wrapped in `<SkillSet>`.
    pub skills: Vec<SkillGroup>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillSet {
    pub id: u32,
    pub title: String,
    pub skills: Vec<SkillGroup>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillGroup {
    pub label: String,
    pub slot: Option<String>,
    pub enabled: bool,
    pub include_in_full_dps: bool,
    pub main_active_skill: usize,
    pub gems: Vec<GemSpec>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GemSpec {
    pub name_spec: String,
    pub skill_id: String,
    pub gem_id: String,
    pub level: u32,
    pub quality: u32,
    pub enabled: bool,
    pub count: u32,
    pub is_support: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConfigSection {
    pub active_config_set: u32,
    pub config_sets: Vec<ConfigSet>,
    pub inputs: BTreeMap<String, ConfigValue>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConfigSet {
    pub id: u32,
    pub title: String,
    pub inputs: BTreeMap<String, ConfigValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ConfigValue {
    Bool(bool),
    Number(f64),
    String(String),
}

impl BuildDocument {
    /// Get the currently active passive tree spec.
    pub fn active_tree_spec(&self) -> Option<&TreeSpec> {
        let idx = self.tree.active_spec.saturating_sub(1);
        self.tree.specs.get(idx).or_else(|| self.tree.specs.first())
    }

    /// Get the active slot -> item_id mapping.
    pub fn active_slots(&self) -> &BTreeMap<String, u32> {
        if let Some(set) = self
            .items
            .item_sets
            .iter()
            .find(|s| s.id == self.items.active_item_set)
            .or_else(|| self.items.item_sets.first())
        {
            &set.slots
        } else {
            &self.items.slots
        }
    }

    /// Mutable access to the active slot -> item_id mapping (for item simulation).
    pub fn active_slots_mut(&mut self) -> &mut BTreeMap<String, u32> {
        let active_id = self.items.active_item_set;
        if let Some(idx) = self
            .items
            .item_sets
            .iter()
            .position(|s| s.id == active_id)
            .or(if self.items.item_sets.is_empty() {
                None
            } else {
                Some(0)
            })
        {
            &mut self.items.item_sets[idx].slots
        } else {
            &mut self.items.slots
        }
    }

    /// Get the active skill groups.
    pub fn active_skills(&self) -> &[SkillGroup] {
        if let Some(set) = self
            .skills
            .skill_sets
            .iter()
            .find(|s| s.id == self.skills.active_skill_set)
            .or_else(|| self.skills.skill_sets.first())
        {
            &set.skills
        } else {
            &self.skills.skills
        }
    }

    /// Get the active config inputs map.
    pub fn active_config(&self) -> &BTreeMap<String, ConfigValue> {
        if let Some(set) = self
            .config
            .config_sets
            .iter()
            .find(|s| s.id == self.config.active_config_set)
            .or_else(|| self.config.config_sets.first())
        {
            &set.inputs
        } else {
            &self.config.inputs
        }
    }

    /// Equip a new parsed item into `slot` (returning a cloned, modified `BuildDocument`).
    pub fn with_swapped_item(&self, slot: &str, item: ParsedItem, raw_text: String) -> Self {
        let mut cloned = self.clone();
        let next_id = cloned
            .items
            .items
            .keys()
            .copied()
            .max()
            .unwrap_or(0)
            + 1;
        cloned.items.items.insert(
            next_id,
            ItemEntry {
                id: next_id,
                raw_text,
                parsed: item,
            },
        );
        cloned
            .active_slots_mut()
            .insert(slot.to_string(), next_id);
        cloned
    }
}

/// Parse a Path of Building 2 XML document into a typed [`BuildDocument`].
pub fn parse_pob_xml(xml: &str) -> Result<BuildDocument, PobError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut doc = BuildDocument::default();
    let mut buf = Vec::new();

    // Parser state
    let mut current_spec: Option<TreeSpec> = None;
    let mut current_item_id: Option<u32> = None;
    let mut current_item_text = String::new();
    let mut current_item_set: Option<ItemSet> = None;
    let mut current_skill_set: Option<SkillSet> = None;
    let mut current_skill_group: Option<SkillGroup> = None;
    let mut current_config_set: Option<ConfigSet> = None;
    let mut in_items = false;
    let mut in_tree = false;
    let mut in_config = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let attrs = read_attrs(e);
                match name.as_str() {
                    "Build" => apply_build_attrs(&mut doc.build, &attrs),
                    "Tree" => {
                        in_tree = true;
                        doc.tree.active_spec = parse_attr_usize(&attrs, "activeSpec").unwrap_or(1);
                    }
                    "Spec" if in_tree => {
                        current_spec = Some(parse_spec_attrs(&attrs));
                    }
                    "Items" => {
                        in_items = true;
                        doc.items.active_item_set =
                            parse_attr_u32(&attrs, "activeItemSet").unwrap_or(1);
                    }
                    "Item" if in_items => {
                        current_item_id = parse_attr_u32(&attrs, "id");
                        current_item_text.clear();
                    }
                    "ItemSet" if in_items => {
                        current_item_set = Some(ItemSet {
                            id: parse_attr_u32(&attrs, "id").unwrap_or(1),
                            title: attrs.get("title").cloned().unwrap_or_default(),
                            slots: BTreeMap::new(),
                        });
                    }
                    "Skills" => {
                        doc.skills.active_skill_set =
                            parse_attr_u32(&attrs, "activeSkillSet").unwrap_or(1);
                    }
                    "SkillSet" => {
                        current_skill_set = Some(SkillSet {
                            id: parse_attr_u32(&attrs, "id").unwrap_or(1),
                            title: attrs.get("title").cloned().unwrap_or_default(),
                            skills: Vec::new(),
                        });
                    }
                    "Skill" => {
                        current_skill_group = Some(parse_skill_group_attrs(&attrs));
                    }
                    "Config" => {
                        in_config = true;
                        doc.config.active_config_set =
                            parse_attr_u32(&attrs, "activeConfigSet").unwrap_or(1);
                    }
                    "ConfigSet" if in_config => {
                        current_config_set = Some(ConfigSet {
                            id: parse_attr_u32(&attrs, "id").unwrap_or(1),
                            title: attrs.get("title").cloned().unwrap_or_default(),
                            inputs: BTreeMap::new(),
                        });
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let attrs = read_attrs(e);
                match name.as_str() {
                    "Build" => apply_build_attrs(&mut doc.build, &attrs),
                    "PlayerStat" => {
                        if let (Some(stat), Some(val_str)) =
                            (attrs.get("stat"), attrs.get("value"))
                        {
                            if let Ok(val) = val_str.parse::<f64>() {
                                doc.build.player_stats.insert(stat.clone(), val);
                            }
                        }
                    }
                    "Spec" if in_tree => {
                        doc.tree.specs.push(parse_spec_attrs(&attrs));
                    }
                    "Socket" => {
                        if let Some(ref mut spec) = current_spec {
                            if let (Some(node_id), Some(item_id)) = (
                                parse_attr_u32(&attrs, "nodeId"),
                                parse_attr_u32(&attrs, "itemId"),
                            ) {
                                if item_id > 0 {
                                    spec.sockets.insert(node_id, item_id);
                                }
                            }
                        }
                    }
                    "Slot" if in_items => {
                        if let (Some(slot_name), Some(item_id)) =
                            (attrs.get("name"), parse_attr_u32(&attrs, "itemId"))
                        {
                            if item_id > 0 {
                                if let Some(ref mut set) = current_item_set {
                                    set.slots.insert(slot_name.clone(), item_id);
                                } else {
                                    doc.items.slots.insert(slot_name.clone(), item_id);
                                }
                            }
                        }
                    }
                    "Gem" => {
                        if let Some(ref mut group) = current_skill_group {
                            group.gems.push(parse_gem_attrs(&attrs));
                        }
                    }
                    "Input" if in_config => {
                        if let Some((k, v)) = parse_config_input(&attrs) {
                            if let Some(ref mut set) = current_config_set {
                                set.inputs.insert(k, v);
                            } else {
                                doc.config.inputs.insert(k, v);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if current_item_id.is_some() {
                    if let Ok(t) = e.unescape() {
                        current_item_text.push_str(&t);
                    }
                }
            }
            Ok(Event::CData(e)) => {
                if current_item_id.is_some() {
                    current_item_text.push_str(&String::from_utf8_lossy(e.as_ref()));
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "Tree" => in_tree = false,
                    "Spec" => {
                        if let Some(spec) = current_spec.take() {
                            doc.tree.specs.push(spec);
                        }
                    }
                    "Items" => in_items = false,
                    "Item" => {
                        if let Some(id) = current_item_id.take() {
                            let raw = current_item_text.trim().to_string();
                            let parsed = parse_item_text(&raw);
                            doc.items.items.insert(
                                id,
                                ItemEntry {
                                    id,
                                    raw_text: raw,
                                    parsed,
                                },
                            );
                            current_item_text.clear();
                        }
                    }
                    "ItemSet" => {
                        if let Some(set) = current_item_set.take() {
                            doc.items.item_sets.push(set);
                        }
                    }
                    "Skill" => {
                        if let Some(group) = current_skill_group.take() {
                            if let Some(ref mut set) = current_skill_set {
                                set.skills.push(group);
                            } else {
                                doc.skills.skills.push(group);
                            }
                        }
                    }
                    "SkillSet" => {
                        if let Some(set) = current_skill_set.take() {
                            doc.skills.skill_sets.push(set);
                        }
                    }
                    "Config" => in_config = false,
                    "ConfigSet" => {
                        if let Some(set) = current_config_set.take() {
                            doc.config.config_sets.push(set);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(PobError::Xml(e.to_string())),
            _ => {}
        }
        buf.clear();
    }

    Ok(doc)
}

fn read_attrs(e: &BytesStart<'_>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref()).to_string();
        let val = attr
            .unescape_value()
            .map(|v| v.to_string())
            .unwrap_or_else(|_| String::from_utf8_lossy(&attr.value).to_string());
        map.insert(key, val);
    }
    map
}

fn parse_attr_u32(attrs: &BTreeMap<String, String>, key: &str) -> Option<u32> {
    attrs.get(key).and_then(|v| v.parse::<u32>().ok())
}

fn parse_attr_usize(attrs: &BTreeMap<String, String>, key: &str) -> Option<usize> {
    attrs.get(key).and_then(|v| v.parse::<usize>().ok())
}

fn parse_attr_bool(attrs: &BTreeMap<String, String>, key: &str, default: bool) -> bool {
    attrs
        .get(key)
        .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
        .unwrap_or(default)
}

fn parse_node_list(s: Option<&String>) -> Vec<u32> {
    s.map(|raw| {
        raw.split(',')
            .filter_map(|tok| tok.trim().parse::<u32>().ok())
            .collect()
    })
    .unwrap_or_default()
}

fn apply_build_attrs(info: &mut BuildInfo, attrs: &BTreeMap<String, String>) {
    if let Some(v) = attrs.get("className") {
        info.class_name = v.clone();
    }
    if let Some(v) = attrs.get("ascendClassName") {
        info.ascendancy_name = v.clone();
    }
    if let Some(v) = parse_attr_u32(attrs, "level") {
        info.level = v;
    }
    if let Some(v) = parse_attr_usize(attrs, "mainSocketGroup") {
        info.main_socket_group = v;
    }
    if let Some(v) = attrs.get("viewMode") {
        info.view_mode = v.clone();
    }
    if let Some(v) = attrs.get("characterName") {
        info.character_name = Some(v.clone());
    }
}

fn parse_spec_attrs(attrs: &BTreeMap<String, String>) -> TreeSpec {
    TreeSpec {
        title: attrs.get("title").cloned().unwrap_or_default(),
        tree_version: attrs.get("treeVersion").cloned().unwrap_or_default(),
        class_id: parse_attr_u32(attrs, "classId").unwrap_or(0),
        ascendancy_id: parse_attr_u32(attrs, "ascendClassId").unwrap_or(0),
        nodes: parse_node_list(attrs.get("nodes")),
        weapon_set_1_nodes: parse_node_list(attrs.get("weaponSet1Nodes")),
        weapon_set_2_nodes: parse_node_list(attrs.get("weaponSet2Nodes")),
        sockets: BTreeMap::new(),
    }
}

fn parse_skill_group_attrs(attrs: &BTreeMap<String, String>) -> SkillGroup {
    SkillGroup {
        label: attrs.get("label").cloned().unwrap_or_default(),
        slot: attrs.get("slot").cloned(),
        enabled: parse_attr_bool(attrs, "enabled", true),
        include_in_full_dps: parse_attr_bool(attrs, "includeInFullDPS", false),
        main_active_skill: parse_attr_usize(attrs, "mainActiveSkill").unwrap_or(1),
        gems: Vec::new(),
    }
}

fn parse_gem_attrs(attrs: &BTreeMap<String, String>) -> GemSpec {
    let name_spec = attrs.get("nameSpec").cloned().unwrap_or_default();
    let skill_id = attrs.get("skillId").cloned().unwrap_or_default();
    let gem_id = attrs.get("gemId").cloned().unwrap_or_default();
    let is_support = skill_id.contains("Support")
        || gem_id.contains("Support")
        || name_spec.ends_with("Support");
    GemSpec {
        name_spec,
        skill_id,
        gem_id,
        level: parse_attr_u32(attrs, "level").unwrap_or(1),
        quality: parse_attr_u32(attrs, "quality").unwrap_or(0),
        enabled: parse_attr_bool(attrs, "enabled", true),
        count: parse_attr_u32(attrs, "count").unwrap_or(1),
        is_support,
    }
}

fn parse_config_input(attrs: &BTreeMap<String, String>) -> Option<(String, ConfigValue)> {
    let name = attrs.get("name")?.clone();
    if let Some(b) = attrs.get("boolean") {
        return Some((name, ConfigValue::Bool(b.eq_ignore_ascii_case("true"))));
    }
    if let Some(n) = attrs.get("number").and_then(|s| s.parse::<f64>().ok()) {
        return Some((name, ConfigValue::Number(n)));
    }
    if let Some(s) = attrs.get("string") {
        return Some((name, ConfigValue::String(s.clone())));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_complete_pob2_xml() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="92" className="Ranger" ascendClassName="Deadeye" mainSocketGroup="1">
        <PlayerStat stat="Life" value="2450"/>
        <PlayerStat stat="TotalEHP" value="18500"/>
        <PlayerStat stat="CombinedDPS" value="420000"/>
    </Build>
    <Tree activeSpec="1">
        <Spec title="Endgame" treeVersion="0_5" classId="2" ascendClassId="1" nodes="100,101,102,200">
            <Sockets>
                <Socket nodeId="200" itemId="2"/>
            </Sockets>
        </Spec>
    </Tree>
    <Skills activeSkillSet="1">
        <SkillSet id="1">
            <Skill enabled="true" includeInFullDPS="true" mainActiveSkill="1" label="Main">
                <Gem nameSpec="Lightning Arrow" skillId="LightningArrowPlayer" level="20" quality="20" enabled="true"/>
                <Gem nameSpec="Martial Tempo" skillId="SupportMartialTempo" level="20" quality="0" enabled="true"/>
            </Skill>
        </SkillSet>
    </Skills>
    <Items activeItemSet="1">
        <Item id="1">
Rarity: RARE
Bramble Horn
Dualstring Bow
Physical Damage: 165-310
Attacks per Second: 1.48
Critical Hit Chance: 7.50%
Implicits: 0
+140% increased Physical Damage
        </Item>
        <Item id="2">
Rarity: RARE
Entropy Eye
Emerald
Implicits: 0
+12% increased Attack Speed
        </Item>
        <ItemSet id="1">
            <Slot name="Weapon 1" itemId="1"/>
        </ItemSet>
    </Items>
    <Config activeConfigSet="1">
        <ConfigSet id="1">
            <Input name="enemyIsBoss" string="Pinnacle"/>
            <Input name="conditionFullLife" boolean="true"/>
        </ConfigSet>
    </Config>
</PathOfBuilding2>"#;

        let doc = parse_pob_xml(xml).expect("xml parse should succeed");
        assert_eq!(doc.build.class_name, "Ranger");
        assert_eq!(doc.build.ascendancy_name, "Deadeye");
        assert_eq!(doc.build.level, 92);
        assert_eq!(doc.build.player_stats.get("Life"), Some(&2450.0));
        assert_eq!(doc.active_tree_spec().unwrap().nodes, vec![100, 101, 102, 200]);
        assert_eq!(doc.active_tree_spec().unwrap().sockets.get(&200), Some(&2));
        assert_eq!(doc.active_skills().len(), 1);
        assert_eq!(doc.active_skills()[0].gems.len(), 2);
        assert!(doc.active_skills()[0].gems[1].is_support);
        assert_eq!(doc.active_slots().get("Weapon 1"), Some(&1));
        assert_eq!(
            doc.active_config().get("enemyIsBoss"),
            Some(&ConfigValue::String("Pinnacle".into()))
        );
    }
}
