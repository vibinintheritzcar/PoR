use por_data::GameData;
use por_pob::BuildDocument;
use serde::{Deserialize, Serialize};

use crate::calc::BuildReport;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AuditSeverity {
    Critical,
    Warning,
    Info,
}

impl AuditSeverity {
    pub fn emoji(self) -> &'static str {
        match self {
            AuditSeverity::Critical => "🔴",
            AuditSeverity::Warning => "🟡",
            AuditSeverity::Info => "🔵",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AuditSeverity::Critical => "CRITICAL",
            AuditSeverity::Warning => "WARNING",
            AuditSeverity::Info => "INFO",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditFinding {
    pub severity: AuditSeverity,
    pub code: String,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditReport {
    pub score: u8,
    pub findings: Vec<AuditFinding>,
}

/// Lint a PoE2 build for common traps: uncapped resistances, missing immunities,
/// over-capped Spirit/Mana reservation, wasted passive points, low accuracy, etc.
pub fn audit_build(doc: &BuildDocument, report: &BuildReport) -> AuditReport {
    audit_build_with_data(doc, report, None)
}

/// Full build audit with optional [`GameData`] for checking gear attribute requirements.
pub fn audit_build_with_data(
    doc: &BuildDocument,
    report: &BuildReport,
    data: Option<&GameData>,
) -> AuditReport {
    let mut findings = Vec::new();
    let def = &report.defence;
    let res = &def.resists;

    // 1. Uncapped Elemental Resistances
    for (name, val, cap) in [
        ("Fire", res.fire, res.fire_max),
        ("Cold", res.cold, res.cold_max),
        ("Lightning", res.lightning, res.lightning_max),
    ] {
        if val < cap {
            findings.push(AuditFinding {
                severity: AuditSeverity::Critical,
                code: format!("RES_UNCAPPED_{}", name.to_uppercase()),
                title: format!("Uncapped {name} Resistance ({val:.0}% / {cap:.0}%)"),
                detail: format!(
                    "Missing {:.0}% {name} Resistance to reach your {cap:.0}% cap.",
                    cap - val
                ),
            });
        }
    }

    // 2. Low Chaos Resistance (skip if Chaos Inoculation)
    if !res.chaos_immune && report.level >= 70 {
        if res.chaos < 0.0 {
            findings.push(AuditFinding {
                severity: AuditSeverity::Critical,
                code: "CHAOS_RES_NEGATIVE".into(),
                title: format!("Negative Chaos Resistance ({:.0}%)", res.chaos),
                detail: "Endgame PoE2 Waystones & Pinnacle bosses deal heavy Chaos hits; aim for at least 50%+ Chaos Res or Chaos Inoculation.".into(),
            });
        } else if res.chaos < 50.0 {
            findings.push(AuditFinding {
                severity: AuditSeverity::Warning,
                code: "CHAOS_RES_LOW".into(),
                title: format!("Low Chaos Resistance ({:.0}%)", res.chaos),
                detail: "Consider pushing Chaos Resistance toward 75% for T15+ maps and Pinnacle encounters.".into(),
            });
        }
    }

    // 3. Over-capped Spirit or Mana reservation
    if def.spirit_unreserved < 0.0 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Critical,
            code: "SPIRIT_OVER_RESERVED".into(),
            title: format!(
                "Over-reserved Spirit ({:.0} / {:.0}, deficit {:.0})",
                def.spirit_reserved,
                def.spirit_total,
                -def.spirit_unreserved
            ),
            detail: "Your active persistent buffs/heralds reserve more Spirit than you have available.".into(),
        });
    }
    if def.mana_reserved_pct > 100.0 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Critical,
            code: "MANA_OVER_RESERVED".into(),
            title: format!("Over-reserved Mana ({:.0}%)", def.mana_reserved_pct),
            detail: "Mana reservation exceeds 100%; disable an aura or add reservation efficiency.".into(),
        });
    }

    // 4. Missing Freeze Immunity (critical in PoE2 endgame)
    if !def.freeze_immune && report.level >= 65 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Warning,
            code: "NO_FREEZE_IMMUNITY".into(),
            title: "Missing Freeze Immunity / Thawing Charm".into(),
            detail: "No Freeze immunity mod or Thawing Charm detected. Getting frozen in PoE2 endgame is frequently fatal.".into(),
        });
    }

    // 5. Missing Corrupted Blood / Bleed Immunity
    if !def.corrupted_blood_immune && !def.bleed_immune && report.level >= 70 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Warning,
            code: "NO_CB_BLEED_IMMUNITY".into(),
            title: "Missing Corrupted Blood / Bleed Immunity".into(),
            detail: "No Corrupted Blood jewel implicit, Staunching Charm, or Bleed immunity detected.".into(),
        });
    }

    // 6. Disconnected / wasted passive points & empty jewel sockets
    if !report.tree.disconnected_nodes.is_empty() {
        findings.push(AuditFinding {
            severity: AuditSeverity::Critical,
            code: "DISCONNECTED_PASSIVES".into(),
            title: format!(
                "{} Disconnected / Wasted Passive Point(s)",
                report.tree.disconnected_nodes.len()
            ),
            detail: format!(
                "Node IDs {:?} are not connected to your class start path.",
                report.tree.disconnected_nodes
            ),
        });
    }
    if !report.tree.empty_jewel_sockets.is_empty() {
        findings.push(AuditFinding {
            severity: AuditSeverity::Warning,
            code: "EMPTY_JEWEL_SOCKETS".into(),
            title: format!(
                "{} Empty Allocated Jewel Socket(s)",
                report.tree.empty_jewel_sockets.len()
            ),
            detail: "You spent passive points allocating jewel socket(s) with no jewel inserted.".into(),
        });
    }

    // 7. Low hit pool for endgame
    let effective_pool = def.life
        + def.energy_shield
        + if def.mind_over_matter { def.mana } else { 0.0 };
    if report.level >= 75 && effective_pool < 2200.0 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Warning,
            code: "LOW_HIT_POOL".into(),
            title: format!("Low Combined Hit Pool ({effective_pool:.0})"),
            detail: "Combined Life + ES (+ MoM Mana) is below 2,200 for a level 75+ character; expect frequent one-shots.".into(),
        });
    }

    // 8. Low Attack Accuracy
    if report.offence.is_attack && report.offence.hit_chance_pct < 95.0 {
        findings.push(AuditFinding {
            severity: AuditSeverity::Warning,
            code: "LOW_ACCURACY".into(),
            title: format!("Low Hit Chance ({:.1}%)", report.offence.hit_chance_pct),
            detail: "Attack builds should aim for 98-100% Hit Chance (add Accuracy or Resolute Technique).".into(),
        });
    }

    // 9. Gear Attribute Requirement checks (when GameData is available)
    if let Some(gd) = data {
        for (slot, &item_id) in doc.active_slots() {
            if slot.contains("Swap") {
                continue;
            }
            let Some(entry) = doc.items.items.get(&item_id) else {
                continue;
            };
            if let Some(base) = gd.bases.find(&entry.parsed.base_type) {
                if base.req.str_req as f64 > def.strength {
                    findings.push(AuditFinding {
                        severity: AuditSeverity::Warning,
                        code: "REQ_STR_UNMET".into(),
                        title: format!("Unmet Strength Req on {slot} ({})", entry.parsed.base_type),
                        detail: format!(
                            "Requires {} Strength, but build has {:.0} Strength.",
                            base.req.str_req, def.strength
                        ),
                    });
                }
                if base.req.dex_req as f64 > def.dexterity {
                    findings.push(AuditFinding {
                        severity: AuditSeverity::Warning,
                        code: "REQ_DEX_UNMET".into(),
                        title: format!("Unmet Dexterity Req on {slot} ({})", entry.parsed.base_type),
                        detail: format!(
                            "Requires {} Dexterity, but build has {:.0} Dexterity.",
                            base.req.dex_req, def.dexterity
                        ),
                    });
                }
                if base.req.int_req as f64 > def.intelligence {
                    findings.push(AuditFinding {
                        severity: AuditSeverity::Warning,
                        code: "REQ_INT_UNMET".into(),
                        title: format!(
                            "Unmet Intelligence Req on {slot} ({})",
                            entry.parsed.base_type
                        ),
                        detail: format!(
                            "Requires {} Intelligence, but build has {:.0} Intelligence.",
                            base.req.int_req, def.intelligence
                        ),
                    });
                }
            }
        }
    }

    // 10. Main skill under-linked
    if report.level >= 65
        && report.offence.main_skill_name != "None"
        && report.offence.support_count < 3
    {
        findings.push(AuditFinding {
            severity: AuditSeverity::Info,
            code: "UNDERLINKED_MAIN_SKILL".into(),
            title: format!(
                "Main Skill '{}' only has {} Support(s)",
                report.offence.main_skill_name, report.offence.support_count
            ),
            detail: "Use Lesser/Greater/Perfect Jeweller's Orbs to add up to 5 supports to your main skill.".into(),
        });
    }

    findings.sort_by_key(|f| f.severity);

    let mut penalty: u32 = 0;
    for f in &findings {
        penalty += match f.severity {
            AuditSeverity::Critical => 20,
            AuditSeverity::Warning => 8,
            AuditSeverity::Info => 3,
        };
    }
    let score = 100u8.saturating_sub(penalty.min(100) as u8);

    AuditReport { score, findings }
}
