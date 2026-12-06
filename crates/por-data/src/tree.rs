use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::DataError;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PassiveNode {
    pub id: u32,
    pub name: String,
    pub is_keystone: bool,
    pub is_notable: bool,
    pub is_jewel_socket: bool,
    pub is_mastery: bool,
    pub is_class_start: bool,
    pub class_start_index: Option<u32>,
    pub ascendancy_name: Option<String>,
    pub stats: Vec<String>,
    /// Undirected adjacency list (node IDs).
    pub neighbors: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassInfo {
    pub id: u32,
    pub name: String,
    pub base_str: f64,
    pub base_dex: f64,
    pub base_int: f64,
    pub start_node_id: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct PassiveTree {
    pub nodes: HashMap<u32, PassiveNode>,
    pub classes: HashMap<String, ClassInfo>,
}

impl PassiveTree {
    /// Load a real PathOfBuilding-PoE2 `tree.json` file (e.g. `src/TreeData/0_5/tree.json`).
    pub fn load_pob2_json(path: &Path) -> Result<Self, DataError> {
        let raw = fs::read_to_string(path)?;
        let root: Value = serde_json::from_str(&raw)?;
        Ok(Self::from_pob2_value(&root))
    }

    pub fn from_pob2_value(root: &Value) -> Self {
        let mut tree = Self::default();
        tree.seed_default_classes();

        // Parse classes if present in tree.json
        if let Some(classes) = root.get("classes").and_then(|v| v.as_array()) {
            for (idx, cls) in classes.iter().enumerate() {
                if let Some(name) = cls.get("name").and_then(|v| v.as_str()) {
                    let base_str = cls.get("base_str").and_then(|v| v.as_f64()).unwrap_or(10.0);
                    let base_dex = cls.get("base_dex").and_then(|v| v.as_f64()).unwrap_or(10.0);
                    let base_int = cls.get("base_int").and_then(|v| v.as_f64()).unwrap_or(10.0);
                    tree.classes.insert(
                        name.to_ascii_lowercase(),
                        ClassInfo {
                            id: idx as u32,
                            name: name.to_string(),
                            base_str,
                            base_dex,
                            base_int,
                            start_node_id: None,
                        },
                    );
                }
            }
        }

        // Parse nodes map (keys are node IDs as strings)
        let mut raw_edges: Vec<(u32, u32)> = Vec::new();
        if let Some(nodes_obj) = root.get("nodes").and_then(|v| v.as_object()) {
            for (key, node_val) in nodes_obj {
                let id = match key.parse::<u32>() {
                    Ok(id) => id,
                    Err(_) => match node_val.get("skill").and_then(|v| v.as_u64()) {
                        Some(s) => s as u32,
                        None => continue,
                    },
                };

                let name = node_val
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let is_keystone = node_val
                    .get("isKeystone")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let is_notable = node_val
                    .get("isNotable")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let is_jewel_socket = node_val
                    .get("isJewelSocket")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let is_mastery = node_val
                    .get("isMastery")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let class_start_index = node_val
                    .get("classStartIndex")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32);
                let ascendancy_name = node_val
                    .get("ascendancyName")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());

                let stats = node_val
                    .get("stats")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|s| s.as_str().map(|st| st.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();

                // Edges from PoB2 `connections` (`[{"id": 11578, "orbit": 0}]`) as well as PoB1 `out`/`in`
                if let Some(arr) = node_val.get("connections").and_then(|v| v.as_array()) {
                    for elem in arr {
                        let target = elem
                            .get("id")
                            .and_then(|v| v.as_u64().map(|n| n as u32).or_else(|| v.as_str().and_then(|s| s.parse::<u32>().ok())))
                            .or_else(|| elem.as_u64().map(|n| n as u32))
                            .or_else(|| elem.as_str().and_then(|s| s.parse::<u32>().ok()));
                        if let Some(t) = target {
                            raw_edges.push((id, t));
                        }
                    }
                }
                for field in ["out", "in"] {
                    if let Some(arr) = node_val.get(field).and_then(|v| v.as_array()) {
                        for elem in arr {
                            let target = elem
                                .as_u64()
                                .map(|n| n as u32)
                                .or_else(|| elem.as_str().and_then(|s| s.parse::<u32>().ok()));
                            if let Some(t) = target {
                                raw_edges.push((id, t));
                            }
                        }
                    }
                }

                if let Some(cls_idx) = class_start_index {
                    for info in tree.classes.values_mut() {
                        if info.id == cls_idx {
                            info.start_node_id = Some(id);
                        }
                    }
                }

                tree.nodes.insert(
                    id,
                    PassiveNode {
                        id,
                        name,
                        is_keystone,
                        is_notable,
                        is_jewel_socket,
                        is_mastery,
                        is_class_start: class_start_index.is_some(),
                        class_start_index,
                        ascendancy_name,
                        stats,
                        neighbors: Vec::new(),
                    },
                );
            }
        }

        // Build undirected adjacency lists
        let mut adj: HashMap<u32, HashSet<u32>> = HashMap::new();
        for (a, b) in raw_edges {
            if a != b && tree.nodes.contains_key(&a) && tree.nodes.contains_key(&b) {
                adj.entry(a).or_default().insert(b);
                adj.entry(b).or_default().insert(a);
            }
        }
        for (id, set) in adj {
            if let Some(node) = tree.nodes.get_mut(&id) {
                let mut vec: Vec<u32> = set.into_iter().collect();
                vec.sort_unstable();
                node.neighbors = vec;
            }
        }

        tree
    }

    pub fn class_info(&self, class_name: &str) -> ClassInfo {
        self.classes
            .get(&class_name.to_ascii_lowercase())
            .cloned()
            .unwrap_or(ClassInfo {
                id: 0,
                name: class_name.to_string(),
                base_str: 10.0,
                base_dex: 10.0,
                base_int: 10.0,
                start_node_id: None,
            })
    }

    fn seed_default_classes(&mut self) {
        let defaults = [
            (0, "Warrior", 15.0, 7.0, 7.0, Some(1)),
            (1, "Ranger", 7.0, 15.0, 7.0, Some(2)),
            (2, "Witch", 7.0, 7.0, 15.0, Some(3)),
            (3, "Sorceress", 7.0, 7.0, 15.0, Some(4)),
            (4, "Monk", 7.0, 11.0, 11.0, Some(5)),
            (5, "Mercenary", 11.0, 11.0, 7.0, Some(6)),
            (6, "Huntress", 7.0, 15.0, 7.0, Some(7)),
            (7, "Druid", 11.0, 7.0, 11.0, Some(8)),
        ];
        for (id, name, base_str, base_dex, base_int, start_node_id) in defaults {
            self.classes.insert(
                name.to_ascii_lowercase(),
                ClassInfo {
                    id,
                    name: name.to_string(),
                    base_str,
                    base_dex,
                    base_int,
                    start_node_id,
                },
            );
        }
    }

    /// Built-in representative PoE2 passive tree subset (used offline before `por sync` is run).
    pub fn builtin_poe2() -> Self {
        let mut tree = Self::default();
        tree.seed_default_classes();

        let nodes = vec![
            // Class starts (IDs 1..=8)
            PassiveNode {
                id: 1,
                name: "Warrior Start".into(),
                is_class_start: true,
                class_start_index: Some(0),
                neighbors: vec![100, 101],
                ..Default::default()
            },
            PassiveNode {
                id: 2,
                name: "Ranger Start".into(),
                is_class_start: true,
                class_start_index: Some(1),
                neighbors: vec![100, 102],
                ..Default::default()
            },
            PassiveNode {
                id: 3,
                name: "Witch Start".into(),
                is_class_start: true,
                class_start_index: Some(2),
                neighbors: vec![103, 104],
                ..Default::default()
            },
            PassiveNode {
                id: 4,
                name: "Sorceress Start".into(),
                is_class_start: true,
                class_start_index: Some(3),
                neighbors: vec![103, 104],
                ..Default::default()
            },
            PassiveNode {
                id: 5,
                name: "Monk Start".into(),
                is_class_start: true,
                class_start_index: Some(4),
                neighbors: vec![102, 103],
                ..Default::default()
            },
            PassiveNode {
                id: 6,
                name: "Mercenary Start".into(),
                is_class_start: true,
                class_start_index: Some(5),
                neighbors: vec![100, 102],
                ..Default::default()
            },
            // Travel & notable nodes
            PassiveNode {
                id: 100,
                name: "Dexterity".into(),
                stats: vec!["+10 to Dexterity".into()],
                neighbors: vec![1, 2, 6, 102, 110],
                ..Default::default()
            },
            PassiveNode {
                id: 101,
                name: "Brute Strength".into(),
                is_notable: true,
                stats: vec![
                    "+25 to Strength".into(),
                    "12% increased maximum Life".into(),
                    "25% increased Physical Damage".into(),
                ],
                neighbors: vec![1, 110, 120],
                ..Default::default()
            },
            PassiveNode {
                id: 102,
                name: "Honed Instincts".into(),
                is_notable: true,
                stats: vec![
                    "18% increased Projectile Damage".into(),
                    "10% increased Attack Speed".into(),
                    "30% increased Evasion Rating".into(),
                ],
                neighbors: vec![2, 5, 6, 100, 111, 200],
                ..Default::default()
            },
            PassiveNode {
                id: 103,
                name: "Raw Mana".into(),
                is_notable: true,
                stats: vec![
                    "15% increased maximum Mana".into(),
                    "35% increased maximum Energy Shield".into(),
                    "20% increased Spell Damage".into(),
                ],
                neighbors: vec![3, 4, 5, 104, 112],
                ..Default::default()
            },
            PassiveNode {
                id: 104,
                name: "Elemental Focus".into(),
                is_notable: true,
                stats: vec![
                    "30% increased Elemental Damage".into(),
                    "12% increased Cast Speed".into(),
                    "+12% to all Elemental Resistances".into(),
                ],
                neighbors: vec![3, 4, 103, 121],
                ..Default::default()
            },
            PassiveNode {
                id: 110,
                name: "Prismatic Skin".into(),
                is_notable: true,
                stats: vec![
                    "+2% to all maximum Elemental Resistances".into(),
                    "+15% to all Elemental Resistances".into(),
                ],
                neighbors: vec![100, 101, 111],
                ..Default::default()
            },
            PassiveNode {
                id: 111,
                name: "Deadly Precision".into(),
                is_notable: true,
                stats: vec![
                    "40% increased Critical Hit Chance".into(),
                    "+30% to Critical Damage Bonus".into(),
                ],
                neighbors: vec![102, 110, 122],
                ..Default::default()
            },
            PassiveNode {
                id: 112,
                name: "Mind Over Matter".into(),
                is_keystone: true,
                stats: vec!["All Damage is taken from Mana before Life".into()],
                neighbors: vec![103, 121],
                ..Default::default()
            },
            PassiveNode {
                id: 120,
                name: "Resolute Technique".into(),
                is_keystone: true,
                stats: vec!["Your hits can't be Evaded".into(), "Never deal Critical Hits".into()],
                neighbors: vec![101],
                ..Default::default()
            },
            PassiveNode {
                id: 121,
                name: "Chaos Inoculation".into(),
                is_keystone: true,
                stats: vec![
                    "Maximum Life becomes 1".into(),
                    "Immune to Chaos Damage".into(),
                ],
                neighbors: vec![104, 112],
                ..Default::default()
            },
            PassiveNode {
                id: 122,
                name: "Acrobatics".into(),
                is_keystone: true,
                stats: vec![
                    "Can Evade all Hits".into(),
                    "70% less Evasion Rating".into(),
                ],
                neighbors: vec![111],
                ..Default::default()
            },
            PassiveNode {
                id: 200,
                name: "Jewel Socket".into(),
                is_jewel_socket: true,
                neighbors: vec![102],
                ..Default::default()
            },
            // Orphaned node for testing disconnected/wasted passive detection
            PassiveNode {
                id: 999,
                name: "Disconnected Travel Node".into(),
                stats: vec!["+5 to Strength".into()],
                neighbors: vec![],
                ..Default::default()
            },
        ];

        for n in nodes {
            tree.nodes.insert(n.id, n);
        }

        tree
    }
}
