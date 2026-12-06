use por_data::GameData;
use por_pob::{BuildDocument, ItemEntry, ParsedItem, parse_item_text};
use serde::{Deserialize, Serialize};

use crate::EngineError;
use crate::calc::{BuildEngine, BuildReport};
use crate::compare::StatDelta;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimResult {
    pub slot: String,
    pub previous_item: Option<String>,
    pub new_item: String,
    pub before: BuildReport,
    pub after: BuildReport,
    pub pinnacle_dps_delta: StatDelta,
    pub ehp_delta: StatDelta,
    pub phys_max_hit_delta: StatDelta,
    pub ele_max_hit_delta: StatDelta,
    pub life_delta: StatDelta,
    pub es_delta: StatDelta,
    pub spirit_delta: StatDelta,
    pub fire_res_delta: f64,
    pub cold_res_delta: f64,
    pub lightning_res_delta: f64,
    pub chaos_res_delta: f64,
}

/// Simulate equipping a raw Ctrl+C trade item into a build and return exact before/after deltas.
///
/// - Automatically compares **Ring 1 vs Ring 2** when a Ring is pasted without `slot_override`,
///   picking whichever slot produces the stronger upgrade.
/// - Automatically sockets **Jewels** into an empty allocated jewel socket (or replaces the first socketed jewel).
pub fn simulate_item_upgrade(
    doc: &BuildDocument,
    data: &GameData,
    raw_item_text: &str,
    slot_override: Option<&str>,
) -> Result<SimResult, EngineError> {
    let parsed: ParsedItem = parse_item_text(raw_item_text);
    if parsed.name.is_empty() && parsed.base_type.is_empty() && parsed.mods.is_empty() {
        return Err(EngineError::InvalidItemText);
    }

    let inferred_slot = if let Some(explicit) = slot_override {
        explicit.trim().to_string()
    } else {
        parsed
            .infer_slot()
            .ok_or_else(|| EngineError::SlotInferenceFailed(parsed.display_name()))?
            .to_string()
    };

    // Smart Ring 1 vs Ring 2 auto-selection when no explicit slot was given
    if slot_override.is_none() && inferred_slot == "Ring 1" {
        let r1 = eval_slot_swap(doc, data, &parsed, raw_item_text, "Ring 1");
        let r2 = eval_slot_swap(doc, data, &parsed, raw_item_text, "Ring 2");
        let score = |r: &SimResult| r.pinnacle_dps_delta.pct_change + r.ehp_delta.pct_change;
        return Ok(if score(&r2) > score(&r1) { r2 } else { r1 });
    }

    // Jewel socket simulation
    if inferred_slot == "Jewel" {
        return Ok(eval_jewel_swap(doc, data, &parsed, raw_item_text));
    }

    Ok(eval_slot_swap(
        doc,
        data,
        &parsed,
        raw_item_text,
        &inferred_slot,
    ))
}

fn eval_slot_swap(
    doc: &BuildDocument,
    data: &GameData,
    parsed: &ParsedItem,
    raw_item_text: &str,
    slot: &str,
) -> SimResult {
    let previous_item = doc
        .active_slots()
        .get(slot)
        .and_then(|id| doc.items.items.get(id))
        .map(|entry| entry.parsed.display_name());

    let engine = BuildEngine::new(data);
    let before = engine.evaluate(doc);

    let new_item_name = parsed.display_name();
    let swapped_doc = doc.with_swapped_item(slot, parsed.clone(), raw_item_text.to_string());
    let after = engine.evaluate(&swapped_doc);

    build_sim_result(slot.to_string(), previous_item, new_item_name, before, after)
}

fn eval_jewel_swap(
    doc: &BuildDocument,
    data: &GameData,
    parsed: &ParsedItem,
    raw_item_text: &str,
) -> SimResult {
    let engine = BuildEngine::new(data);
    let before = engine.evaluate(doc);

    let mut cloned = doc.clone();
    let next_id = cloned.items.items.keys().copied().max().unwrap_or(0) + 1;
    cloned.items.items.insert(
        next_id,
        ItemEntry {
            id: next_id,
            raw_text: raw_item_text.to_string(),
            parsed: parsed.clone(),
        },
    );

    let mut previous_item = None;
    let mut slot_label = "Jewel Socket".to_string();

    if let Some(empty_node) = before.tree.empty_jewel_sockets.first().copied() {
        slot_label = format!("Jewel Socket #{empty_node}");
        let active_idx = cloned.tree.active_spec.saturating_sub(1);
        if let Some(spec) = cloned.tree.specs.get_mut(active_idx) {
            spec.sockets.insert(empty_node, next_id);
        }
    } else if let Some(first_node) = before.tree.allocated_jewel_sockets.first().copied() {
        slot_label = format!("Jewel Socket #{first_node}");
        let active_idx = cloned.tree.active_spec.saturating_sub(1);
        if let Some(spec) = cloned.tree.specs.get_mut(active_idx) {
            if let Some(old_id) = spec.sockets.insert(first_node, next_id) {
                previous_item = doc
                    .items
                    .items
                    .get(&old_id)
                    .map(|e| e.parsed.display_name());
            }
        }
    } else {
        // Fallback: attach to a synthetic socket node if tree has no known jewel socket
        let active_idx = cloned.tree.active_spec.saturating_sub(1);
        if let Some(spec) = cloned.tree.specs.get_mut(active_idx) {
            spec.sockets.insert(0, next_id);
        }
    }

    let after = engine.evaluate(&cloned);
    build_sim_result(slot_label, previous_item, parsed.display_name(), before, after)
}

fn build_sim_result(
    slot: String,
    previous_item: Option<String>,
    new_item: String,
    before: BuildReport,
    after: BuildReport,
) -> SimResult {
    let before_ele_mh = min_ele_max_hit(&before);
    let after_ele_mh = min_ele_max_hit(&after);

    SimResult {
        slot,
        previous_item,
        new_item,
        pinnacle_dps_delta: StatDelta::new(
            before.offence.combined_pinnacle_dps,
            after.offence.combined_pinnacle_dps,
        ),
        ehp_delta: StatDelta::new(before.defence.total_ehp, after.defence.total_ehp),
        phys_max_hit_delta: StatDelta::new(
            before.defence.max_hit.physical,
            after.defence.max_hit.physical,
        ),
        ele_max_hit_delta: StatDelta::new(before_ele_mh, after_ele_mh),
        life_delta: StatDelta::new(before.defence.life, after.defence.life),
        es_delta: StatDelta::new(before.defence.energy_shield, after.defence.energy_shield),
        spirit_delta: StatDelta::new(
            before.defence.spirit_unreserved,
            after.defence.spirit_unreserved,
        ),
        fire_res_delta: after.defence.resists.fire - before.defence.resists.fire,
        cold_res_delta: after.defence.resists.cold - before.defence.resists.cold,
        lightning_res_delta: after.defence.resists.lightning - before.defence.resists.lightning,
        chaos_res_delta: after.defence.resists.chaos - before.defence.resists.chaos,
        before,
        after,
    }
}

fn min_ele_max_hit(report: &BuildReport) -> f64 {
    report
        .defence
        .max_hit
        .fire
        .min(report.defence.max_hit.cold)
        .min(report.defence.max_hit.lightning)
}
