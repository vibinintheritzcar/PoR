use std::collections::{BTreeSet, HashSet};

use por_data::GameData;
use por_pob::BuildDocument;
use serde::{Deserialize, Serialize};

use crate::calc::{BuildEngine, BuildReport};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct StatDelta {
    pub before: f64,
    pub after: f64,
    pub diff: f64,
    pub pct_change: f64,
}

impl StatDelta {
    pub fn new(before: f64, after: f64) -> Self {
        let diff = after - before;
        let pct_change = if before.abs() > 1e-6 {
            (diff / before) * 100.0
        } else if after.abs() > 1e-6 {
            100.0
        } else {
            0.0
        };
        Self {
            before,
            after,
            diff,
            pct_change: (pct_change * 10.0).round() / 10.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GearDiff {
    pub slot: String,
    pub left_item: Option<String>,
    pub right_item: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildComparison {
    pub left: BuildReport,
    pub right: BuildReport,
    pub pinnacle_dps: StatDelta,
    pub total_ehp: StatDelta,
    pub phys_max_hit: StatDelta,
    pub life: StatDelta,
    pub energy_shield: StatDelta,
    pub spirit_unreserved: StatDelta,
    pub passive_points_delta: isize,
    pub keystones_added: Vec<String>,
    pub keystones_removed: Vec<String>,
    pub gear_diffs: Vec<GearDiff>,
}

/// Compare two PoB2 builds side-by-side (`left` -> `right`).
pub fn compare_builds(
    left_doc: &BuildDocument,
    right_doc: &BuildDocument,
    data: &GameData,
) -> BuildComparison {
    let engine = BuildEngine::new(data);
    let left = engine.evaluate(left_doc);
    let right = engine.evaluate(right_doc);

    let left_ks: HashSet<&str> = left.tree.keystones.iter().map(|s| s.as_str()).collect();
    let right_ks: HashSet<&str> = right.tree.keystones.iter().map(|s| s.as_str()).collect();

    let mut keystones_added: Vec<String> = right_ks
        .difference(&left_ks)
        .map(|s| (*s).to_string())
        .collect();
    let mut keystones_removed: Vec<String> = left_ks
        .difference(&right_ks)
        .map(|s| (*s).to_string())
        .collect();
    keystones_added.sort();
    keystones_removed.sort();

    // Collect gear diffs across all occupied slots
    let mut all_slots: BTreeSet<String> = BTreeSet::new();
    for slot in left_doc.active_slots().keys() {
        if !slot.contains("Swap") {
            all_slots.insert(slot.clone());
        }
    }
    for slot in right_doc.active_slots().keys() {
        if !slot.contains("Swap") {
            all_slots.insert(slot.clone());
        }
    }

    let mut gear_diffs = Vec::new();
    for slot in all_slots {
        let l_name = left_doc
            .active_slots()
            .get(&slot)
            .and_then(|id| left_doc.items.items.get(id))
            .map(|e| e.parsed.display_name());
        let r_name = right_doc
            .active_slots()
            .get(&slot)
            .and_then(|id| right_doc.items.items.get(id))
            .map(|e| e.parsed.display_name());
        if l_name != r_name {
            gear_diffs.push(GearDiff {
                slot,
                left_item: l_name,
                right_item: r_name,
            });
        }
    }

    let passive_points_delta =
        right.tree.allocated_count as isize - left.tree.allocated_count as isize;

    BuildComparison {
        pinnacle_dps: StatDelta::new(
            left.offence.combined_pinnacle_dps,
            right.offence.combined_pinnacle_dps,
        ),
        total_ehp: StatDelta::new(left.defence.total_ehp, right.defence.total_ehp),
        phys_max_hit: StatDelta::new(
            left.defence.max_hit.physical,
            right.defence.max_hit.physical,
        ),
        life: StatDelta::new(left.defence.life, right.defence.life),
        energy_shield: StatDelta::new(left.defence.energy_shield, right.defence.energy_shield),
        spirit_unreserved: StatDelta::new(
            left.defence.spirit_unreserved,
            right.defence.spirit_unreserved,
        ),
        passive_points_delta,
        keystones_added,
        keystones_removed,
        gear_diffs,
        left,
        right,
    }
}
