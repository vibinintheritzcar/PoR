mod commands;
mod embeds;

use std::path::PathBuf;
use std::sync::Arc;

use poise::serenity_prelude::{
    self as serenity, ActionRowComponent, CreateActionRow, CreateInputText,
    CreateInteractionResponse, CreateInteractionResponseMessage, CreateMessage, CreateModal,
    FullEvent, GatewayIntents, GuildId, InputTextStyle, Interaction,
};
use por_data::GameData;
use por_engine::{BuildEngine, audit_build_with_data, simulate_item_upgrade};
use por_pob::{extract_build_links, load_build};

use crate::commands::{BotError, BotState, build_card_components};
use crate::embeds::{audit_embed, build_card_embed, sim_embed};

#[tokio::main]
async fn main() -> Result<(), BotError> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "por_bot=info,por_data=info".into()),
        )
        .init();

    let token = std::env::var("DISCORD_TOKEN")
        .expect("DISCORD_TOKEN environment variable must be set to run por-bot");
    let data_dir = PathBuf::from(
        std::env::var("POR_DATA_DIR").unwrap_or_else(|_| "data_cache".to_string()),
    );
    let guild_id = std::env::var("DISCORD_GUILD_ID")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .map(GuildId::new);

    let game_data = Arc::new(GameData::load_or_builtin(&data_dir));
    let state_data = Arc::clone(&game_data);

    let intents = GatewayIntents::GUILDS
        | GatewayIntents::GUILD_MESSAGES
        | GatewayIntents::MESSAGE_CONTENT;

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![
                commands::build(),
                commands::sim(),
                commands::compare(),
                commands::audit(),
                commands::item(),
            ],
            event_handler: |ctx, event, _framework, state| {
                Box::pin(handle_event(ctx, event, state))
            },
            ..Default::default()
        })
        .setup(move |ctx, ready, framework| {
            Box::pin(async move {
                tracing::info!("Logged in as {}", ready.user.name);
                if let Some(gid) = guild_id {
                    poise::builtins::register_in_guild(ctx, &framework.options().commands, gid)
                        .await?;
                    tracing::info!(guild = %gid, "Registered guild slash commands");
                } else {
                    poise::builtins::register_globally(ctx, &framework.options().commands).await?;
                    tracing::info!("Registered global slash commands");
                }
                Ok(BotState::new(state_data))
            })
        })
        .build();

    let mut client = serenity::ClientBuilder::new(token, intents)
        .framework(framework)
        .await?;

    client.start().await?;
    Ok(())
}

/// Handles:
/// 1. Auto-Embed Build Cards when PoB2 links appear in chat.
/// 2. Interactive `🧪 Sim Trade Item` modal + `🩺 Run Audit` buttons on Build Cards.
async fn handle_event(
    ctx: &serenity::Context,
    event: &FullEvent,
    state: &BotState,
) -> Result<(), BotError> {
    match event {
        FullEvent::Message { new_message } => {
            if new_message.author.bot {
                return Ok(());
            }
            let links = extract_build_links(&new_message.content);
            if links.is_empty() {
                return Ok(());
            }

            // Process up to 2 links per message to avoid chat spam
            for link in links.into_iter().take(2) {
                match load_build(&link.original_url).await {
                    Ok(doc) => {
                        let report = BuildEngine::new(&state.data).evaluate(&doc);
                        let audit = audit_build_with_data(&doc, &report, Some(&state.data));
                        let thumb = state.build_thumbnail(&doc);
                        let cache_id = state.cache_build(doc).await;
                        let embed = build_card_embed(
                            &report,
                            &audit,
                            Some(&link.original_url),
                            thumb.as_deref(),
                        );
                        let reply = CreateMessage::new()
                            .reference_message(new_message)
                            .embed(embed)
                            .components(build_card_components(cache_id));
                        if let Err(err) = new_message.channel_id.send_message(&ctx.http, reply).await {
                            tracing::warn!(%err, url = %link.original_url, "Failed to send auto-embed");
                        }
                    }
                    Err(err) => {
                        tracing::debug!(%err, url = %link.original_url, "Ignoring non-PoB or unreachable link");
                    }
                }
            }
        }
        FullEvent::InteractionCreate { interaction } => match interaction {
            Interaction::Component(comp) => {
                let custom_id = comp.data.custom_id.as_str();
                if let Some(id_str) = custom_id.strip_prefix("por_audit:") {
                    if let Ok(cache_id) = id_str.parse::<u64>() {
                        if let Some(doc) = state.get_cached_build(cache_id).await {
                            let report = BuildEngine::new(&state.data).evaluate(&doc);
                            let audit = audit_build_with_data(&doc, &report, Some(&state.data));
                            let resp = CreateInteractionResponse::Message(
                                CreateInteractionResponseMessage::new()
                                    .embed(audit_embed(&report, &audit)),
                            );
                            let _ = comp.create_response(&ctx.http, resp).await;
                        } else {
                            let resp = CreateInteractionResponse::Message(
                                CreateInteractionResponseMessage::new()
                                    .content("This build card has expired from cache — please re-run `/audit` with the PoB link.")
                                    .ephemeral(true),
                            );
                            let _ = comp.create_response(&ctx.http, resp).await;
                        }
                    }
                } else if let Some(id_str) = custom_id.strip_prefix("por_sim_open:") {
                    if let Ok(cache_id) = id_str.parse::<u64>() {
                        let modal = CreateModal::new(
                            format!("por_sim_submit:{cache_id}"),
                            "Simulate Trade Item (Ctrl+C)",
                        )
                        .components(vec![
                            CreateActionRow::InputText(
                                CreateInputText::new(
                                    InputTextStyle::Paragraph,
                                    "Paste in-game Ctrl+C item text",
                                    "item_text",
                                )
                                .placeholder("Item Class: Bows\nRarity: Rare\n...")
                                .required(true),
                            ),
                            CreateActionRow::InputText(
                                CreateInputText::new(
                                    InputTextStyle::Short,
                                    "Slot Override (optional)",
                                    "slot",
                                )
                                .placeholder("Auto-detected (or e.g. Weapon 1, Ring 2)")
                                .required(false),
                            ),
                        ]);
                        let _ = comp
                            .create_response(&ctx.http, CreateInteractionResponse::Modal(modal))
                            .await;
                    }
                }
            }
            Interaction::Modal(modal) => {
                if let Some(id_str) = modal.data.custom_id.strip_prefix("por_sim_submit:") {
                    if let Ok(cache_id) = id_str.parse::<u64>() {
                        let mut item_text = String::new();
                        let mut slot_override: Option<String> = None;
                        for row in &modal.data.components {
                            for comp in &row.components {
                                if let ActionRowComponent::InputText(input) = comp {
                                    if input.custom_id == "item_text" {
                                        item_text = input.value.clone().unwrap_or_default();
                                    } else if input.custom_id == "slot" {
                                        let v = input.value.clone().unwrap_or_default();
                                        if !v.trim().is_empty() {
                                            slot_override = Some(v);
                                        }
                                    }
                                }
                            }
                        }

                        let resp = if let Some(doc) = state.get_cached_build(cache_id).await {
                            match simulate_item_upgrade(
                                &doc,
                                &state.data,
                                &item_text,
                                slot_override.as_deref(),
                            ) {
                                Ok(sim) => CreateInteractionResponse::Message(
                                    CreateInteractionResponseMessage::new().embed(sim_embed(
                                        &sim,
                                        state.item_text_thumbnail(&item_text).as_deref(),
                                    )),
                                ),
                                Err(err) => CreateInteractionResponse::Message(
                                    CreateInteractionResponseMessage::new()
                                        .content(format!("Could not simulate item: {err}"))
                                        .ephemeral(true),
                                ),
                            }
                        } else {
                            CreateInteractionResponse::Message(
                                CreateInteractionResponseMessage::new()
                                    .content("This build card expired from cache — please use `/sim` directly.")
                                    .ephemeral(true),
                            )
                        };
                        let _ = modal.create_response(&ctx.http, resp).await;
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
    Ok(())
}
