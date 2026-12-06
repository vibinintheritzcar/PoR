use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use poise::CreateReply;
use poise::serenity_prelude::{ButtonStyle, CreateActionRow, CreateButton};
use por_data::GameData;
use por_engine::{BuildEngine, audit_build_with_data, compare_builds, simulate_item_upgrade};
use por_pob::{BuildDocument, load_build};
use tokio::sync::RwLock;

use crate::embeds::{audit_embed, build_card_embed, compare_embed, sim_embed};

const MAX_CACHED_BUILDS: usize = 256;

pub struct BotState {
    pub data: Arc<GameData>,
    cache: RwLock<HashMap<u64, Arc<BuildDocument>>>,
    next_id: AtomicU64,
}

impl BotState {
    pub fn new(data: Arc<GameData>) -> Self {
        Self {
            data,
            cache: RwLock::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    /// Cache a decoded [`BuildDocument`] and return a short handle ID for interactive card buttons.
    pub async fn cache_build(&self, doc: BuildDocument) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut map = self.cache.write().await;
        if map.len() >= MAX_CACHED_BUILDS {
            // Evict oldest entry (lowest ID)
            if let Some(&oldest) = map.keys().min() {
                map.remove(&oldest);
            }
        }
        map.insert(id, Arc::new(doc));
        id
    }

    pub async fn get_cached_build(&self, id: u64) -> Option<Arc<BuildDocument>> {
        self.cache.read().await.get(&id).cloned()
    }
}

/// Interactive action buttons attached to every Build Card embed.
pub fn build_card_components(cache_id: u64) -> Vec<CreateActionRow> {
    vec![CreateActionRow::Buttons(vec![
        CreateButton::new(format!("por_sim_open:{cache_id}"))
            .label("Sim Trade Item")
            .emoji('🧪')
            .style(ButtonStyle::Primary),
        CreateButton::new(format!("por_audit:{cache_id}"))
            .label("Run Audit")
            .emoji('🩺')
            .style(ButtonStyle::Secondary),
    ])]
}

pub type BotError = Box<dyn std::error::Error + Send + Sync>;
pub type Context<'a> = poise::Context<'a, BotState, BotError>;

/// Decode and display a full PoE2 Build Card (EHP, Max Hit, Pinnacle DPS, Resists, Spirit/Auras).
#[poise::command(slash_command)]
pub async fn build(
    ctx: Context<'_>,
    #[description = "pobb.in / Maxroll / Pastebin URL or raw PoB2 share code"] pob: String,
) -> Result<(), BotError> {
    ctx.defer().await?;
    let doc = load_build(&pob).await?;
    let report = BuildEngine::new(&ctx.data().data).evaluate(&doc);
    let audit = audit_build_with_data(&doc, &report, Some(&ctx.data().data));
    let cache_id = ctx.data().cache_build(doc).await;
    let source_url = if pob.starts_with("http") {
        Some(pob.as_str())
    } else {
        None
    };
    ctx.send(
        CreateReply::default()
            .embed(build_card_embed(&report, &audit, source_url))
            .components(build_card_components(cache_id)),
    )
    .await?;
    Ok(())
}

/// Simulate equipping a Ctrl+C trade item into your PoB2 build to see exact DPS & EHP deltas.
#[poise::command(slash_command)]
pub async fn sim(
    ctx: Context<'_>,
    #[description = "pobb.in / Pastebin URL or raw PoB2 share code"] pob: String,
    #[description = "Raw item text copied with Ctrl+C in-game or from trade site"] item_text: String,
    #[description = "Optional slot override (e.g. Weapon 1, Ring 2, Body Armour)"]
    slot: Option<String>,
) -> Result<(), BotError> {
    ctx.defer().await?;
    let doc = load_build(&pob).await?;
    let result = simulate_item_upgrade(&doc, &ctx.data().data, &item_text, slot.as_deref())?;
    ctx.send(CreateReply::default().embed(sim_embed(&result)))
        .await?;
    Ok(())
}

/// Compare two PoB2 builds side-by-side (Keystones, Gear, DPS, EHP, Max Hit).
#[poise::command(slash_command)]
pub async fn compare(
    ctx: Context<'_>,
    #[description = "Baseline build (e.g. league starter) URL or PoB2 code"] left: String,
    #[description = "Comparison build (e.g. endgame) URL or PoB2 code"] right: String,
) -> Result<(), BotError> {
    ctx.defer().await?;
    let (left_doc, right_doc) = tokio::try_join!(load_build(&left), load_build(&right))?;
    let cmp = compare_builds(&left_doc, &right_doc, &ctx.data().data);
    ctx.send(CreateReply::default().embed(compare_embed(&cmp)))
        .await?;
    Ok(())
}

/// Lint a PoB2 build for common traps (resists, immunities, Spirit reservation, wasted passives).
#[poise::command(slash_command)]
pub async fn audit(
    ctx: Context<'_>,
    #[description = "pobb.in / Maxroll / Pastebin URL or raw PoB2 share code"] pob: String,
) -> Result<(), BotError> {
    ctx.defer().await?;
    let doc = load_build(&pob).await?;
    let report = BuildEngine::new(&ctx.data().data).evaluate(&doc);
    let audit = audit_build_with_data(&doc, &report, Some(&ctx.data().data));
    ctx.send(CreateReply::default().embed(audit_embed(&report, &audit)))
        .await?;
    Ok(())
}
