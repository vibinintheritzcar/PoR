use std::collections::{HashSet, VecDeque};

use por_data::PassiveTree;
use por_pob::TreeSpec;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TreeAnalysis {
    pub allocated_count: usize,
    pub keystones: Vec<String>,
    pub notables: Vec<String>,
    pub allocated_jewel_sockets: Vec<u32>,
    pub empty_jewel_sockets: Vec<u32>,
    /// Nodes allocated in the spec that are not reachable from the class start (or main tree component).
    pub disconnected_nodes: Vec<u32>,
    /// Unknown node IDs (e.g., if tree.json has not been synced for this PoB2 patch version).
    pub unknown_nodes: Vec<u32>,
}

/// Analyze a build's passive tree spec against the loaded [`PassiveTree`].
pub fn analyze_tree(tree: &PassiveTree, spec: &TreeSpec, class_name: &str) -> TreeAnalysis {
    let mut analysis = TreeAnalysis {
        allocated_count: spec.nodes.len(),
        ..Default::default()
    };

    let allocated_set: HashSet<u32> = spec.nodes.iter().copied().collect();
    let mut known_allocated: HashSet<u32> = HashSet::new();

    for &node_id in &spec.nodes {
        if let Some(node) = tree.nodes.get(&node_id) {
            known_allocated.insert(node_id);
            if node.is_keystone && !node.name.is_empty() {
                analysis.keystones.push(node.name.clone());
            } else if node.is_notable && !node.name.is_empty() {
                analysis.notables.push(node.name.clone());
            }
            if node.is_jewel_socket {
                analysis.allocated_jewel_sockets.push(node_id);
                if !spec.sockets.contains_key(&node_id) {
                    analysis.empty_jewel_sockets.push(node_id);
                }
            }
        } else {
            analysis.unknown_nodes.push(node_id);
        }
    }

    analysis.keystones.sort();
    analysis.keystones.dedup();
    analysis.notables.sort();
    analysis.notables.dedup();

    // Connectivity check via BFS from class start node (if present in tree).
    if !known_allocated.is_empty() {
        let class_start = tree.class_info(class_name).start_node_id;
        let mut seeds: Vec<u32> = Vec::new();
        if let Some(start_id) = class_start {
            if tree.nodes.contains_key(&start_id) {
                seeds.push(start_id);
            }
        }
        // Also seed from any allocated class start node
        for &id in &known_allocated {
            if let Some(n) = tree.nodes.get(&id) {
                if n.is_class_start {
                    seeds.push(id);
                }
            }
        }

        if !seeds.is_empty() {
            let mut visited: HashSet<u32> = HashSet::new();
            let mut queue: VecDeque<u32> = VecDeque::new();
            for s in seeds {
                visited.insert(s);
                queue.push_back(s);
            }

            while let Some(curr) = queue.pop_front() {
                if let Some(node) = tree.nodes.get(&curr) {
                    for &nbr in &node.neighbors {
                        if known_allocated.contains(&nbr) && visited.insert(nbr) {
                            queue.push_back(nbr);
                        }
                    }
                }
            }

            for &id in &known_allocated {
                // Ascendancy nodes live on a separate sub-graph, so don't flag them as disconnected.
                let is_ascendancy = tree
                    .nodes
                    .get(&id)
                    .and_then(|n| n.ascendancy_name.as_ref())
                    .is_some();
                if !visited.contains(&id) && !is_ascendancy {
                    analysis.disconnected_nodes.push(id);
                }
            }
            analysis.disconnected_nodes.sort_unstable();
        }
    }

    // Subtract class start node if it was included in `spec.nodes`
    if let Some(start_id) = tree.class_info(class_name).start_node_id {
        if allocated_set.contains(&start_id) {
            analysis.allocated_count = analysis.allocated_count.saturating_sub(1);
        }
    }

    analysis
}
