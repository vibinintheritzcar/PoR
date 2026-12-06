pub mod audit;
pub mod calc;
pub mod compare;
pub mod defence;
pub mod gear;
pub mod mod_db;
pub mod mod_parser;
pub mod offence;
pub mod quests;
pub mod sim;
pub mod tree_solver;

use thiserror::Error;

pub use audit::{AuditFinding, AuditReport, AuditSeverity, audit_build, audit_build_with_data};
pub use calc::{BuildEngine, BuildReport, OracleDiff};
pub use compare::{BuildComparison, GearDiff, StatDelta, compare_builds};
pub use defence::{DefenceSummary, MaxHitSummary, ReservationEntry, ResistSummary};
pub use gear::{
    equipped_gear, hero_item, item_art, item_view, skill_groups, GearSlot, GemView, ItemView,
    SkillGroupView,
};
pub use mod_db::{CalcContext, ModDB, ModTag, ModType, Modifier, mod_flags};
pub use offence::OffenceSummary;
pub use sim::{SimResult, simulate_item_upgrade};
pub use tree_solver::TreeAnalysis;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("could not infer equipment slot for item '{0}'; please specify a slot explicitly")]
    SlotInferenceFailed(String),
    #[error("item text could not be parsed (empty or invalid)")]
    InvalidItemText,
}
