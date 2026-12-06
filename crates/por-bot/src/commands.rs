use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use poise::CreateReply;
use poise::serenity_prelude::{ButtonStyle, CreateActionRow, CreateButton};
use por_data::{ArtRef, GameData, ImageFormat, REPOE_POE2_BASE_URL};
use por_engine::{
    BuildEngine, audit_build_with_data, compare_builds, equipped_gear, hero_item, item_art,
    simulate_item_upgrade,
};
use por_pob::{BuildDocument, load_build, parse_item_text};
use tokio::sync::RwLock;

use crate::embeds::{art_embed, audit_embed, build_card_embed, compare_embed, sim_embed};

const MAX_CACHED_BUILDS: usize = 256;

pub struct BotState {
    pub data: Arc<GameData>,
    /// Base URL for item images (RePoE by default; set `POR_IMAGE_BASE_URL` to use a
    /// mirror such as `por-web`'s `https://your-host/img`).
    pub image_base_url: String,
    cache: RwLock<HashMap<u64, Arc<BuildDocument>>>,
    next_id: AtomicU64,
}

impl BotState {
    pub fn new(data: Arc<GameData>) -> Self {
        let image_base_url = std::env::var("POR_IMAGE_BASE_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| REPOE_POE2_BASE_URL.to_string());
        Self {
            data,
            image_base_url,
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

    /// Absolute PNG URL for an art reference (Discord renders PNG reliably).
    pub fn art_url(&self, art: &ArtRef) -> String {
        art.url(&self.image_base_url, ImageFormat::Png)
    }

    /// Thumbnail for a build card: the main-hand weapon (or best available item).
    pub fn build_thumbnail(&self, doc: &BuildDocument) -> Option<String> {
        let gear = equipped_gear(doc, &self.data);
        hero_item(&gear)
            .and_then(|g| g.item.art.as_ref())
            .map(|a| self.art_url(a))
    }

    /// Thumbnail for a pasted Ctrl+C item.
    pub fn item_text_thumbnail(&self, item_text: &str) -> Option<String> {
        item_art(&self.data.art, &parse_item_text(item_text)).map(|a| self.art_url(&a))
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
    let thumb = ctx.data().build_thumbnail(&doc);
    let cache_id = ctx.data().cache_build(doc).await;
    let source_url = if pob.starts_with("http") {
        Some(pob.as_str())
    } else {
        None
    };
    ctx.send(
        CreateReply::default()
            .embed(build_card_embed(
                &report,
                &audit,
                source_url,
                thumb.as_deref(),
            ))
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
    let thumb = ctx.data().item_text_thumbnail(&item_text);
    ctx.send(CreateReply::default().embed(sim_embed(&result, thumb.as_deref())))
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

async fn autocomplete_item(ctx: Context<'_>, partial: &str) -> Vec<String> {
    ctx.data()
        .data
        .art
        .search(partial, 25)
        .into_iter()
        .map(|a| a.matched_name)
        .collect()
}

/// Show the artwork for a unique, base type, or skill gem.
#[poise::command(slash_command)]
pub async fn item(
    ctx: Context<'_>,
    #[description = "Unique name, base type, or skill gem (e.g. Astramentis, Gold Ring, Fireball)"]
    #[autocomplete = "autocomplete_item"]
    name: String,
) -> Result<(), BotError> {
    let art = &ctx.data().data.art;
    let found = art.resolve_name(&name).or_else(|| art.gem_icon(&name));
    match found {
        Some(a) => {
            let url = ctx.data().art_url(&a);
            let class = art
                .uniques
                .get(&a.matched_name.to_ascii_lowercase())
                .filter(|_| a.source == por_data::ArtSource::Unique)
                .or_else(|| art.bases.get(&a.matched_name.to_ascii_lowercase()))
                .or_else(|| art.gems.get(&a.matched_name.to_ascii_lowercase()))
                .map(|e| e.class.clone())
                .unwrap_or_default();
            ctx.send(CreateReply::default().embed(art_embed(&a, &class, &url)))
                .await?;
        }
        None => {
            ctx.send(
                CreateReply::default()
                    .content(format!("No item or gem art found for `{name}`."))
                    .ephemeral(true),
            )
            .await?;
        }
    }
    Ok(())
}
