use poise::serenity_prelude::{Color, CreateEmbed, CreateEmbedFooter};
use por_data::{ArtRef, ArtSource};
use por_engine::{
    AuditReport, AuditSeverity, BuildComparison, BuildReport, SimResult, StatDelta,
};

/// Format large numbers compactly (e.g. `1.42M`, `285.4k`, `4,210`).
pub fn fmt_num(v: f64) -> String {
    if v.is_infinite() {
        return "∞".to_string();
    }
    let abs = v.abs();
    if abs >= 1_000_000.0 {
        format!("{:.2}M", v / 1_000_000.0)
    } else if abs >= 10_000.0 {
        format!("{:.1}k", v / 1_000.0)
    } else {
        format!("{:.0}", v)
    }
}

pub fn fmt_delta(d: &StatDelta) -> String {
    let arrow = if d.diff > 0.0 {
        "▲"
    } else if d.diff < 0.0 {
        "▼"
    } else {
        "•"
    };
    format!(
        "{} → **{}** ({} {:+.1}%)",
        fmt_num(d.before),
        fmt_num(d.after),
        arrow,
        d.pct_change
    )
}

/// Build the Auto-Embed / `/build` rich Discord card.
pub fn build_card_embed(
    report: &BuildReport,
    audit: &AuditReport,
    source_url: Option<&str>,
    thumbnail_url: Option<&str>,
) -> CreateEmbed {
    let d = &report.defence;
    let o = &report.offence;

    let class_title = if report.ascendancy_name.is_empty() {
        report.class_name.clone()
    } else {
        format!("{} ({})", report.ascendancy_name, report.class_name)
    };

    let mut embed = CreateEmbed::new()
        .title(format!(
            "Lv{} {} — {}",
            report.level, class_title, o.main_skill_name
        ))
        .color(Color::from_rgb(212, 162, 76))
        .field(
            "⚔️ Offence (Pinnacle Boss)",
            format!(
                "**{}** DPS{}{}\nSpeed: `{:.2}/s` • Crit: `{:.1}%` (`{:.0}%`)\nHit: `{:.0}%` • Supports: `{}`",
                fmt_num(o.combined_pinnacle_dps),
                if o.dot_dps > 0.0 {
                    format!(" ({} DoT)", fmt_num(o.dot_dps))
                } else {
                    String::new()
                },
                if (o.full_dps - o.combined_pinnacle_dps).abs() > 1.0 {
                    format!(" • Full: **{}**", fmt_num(o.full_dps))
                } else {
                    String::new()
                },
                o.attacks_or_casts_per_sec,
                o.crit_chance_pct,
                o.crit_multiplier_pct,
                o.hit_chance_pct,
                o.support_count,
            ),
            true,
        )
        .field(
            "🛡️ Defences & EHP",
            format!(
                "True EHP: **{}**\nLife: `{}` • ES: `{}`{}\nArmour: `{}` • Eva: `{}` (`{:.0}%`) • Block: `{:.0}%`{}",
                fmt_num(d.total_ehp),
                fmt_num(d.life),
                fmt_num(d.energy_shield),
                if d.mind_over_matter {
                    format!(" • MoM `{}`", fmt_num(d.mana))
                } else {
                    String::new()
                },
                fmt_num(d.armour),
                fmt_num(d.evasion),
                d.evade_chance,
                d.block_chance,
                if d.deflection_rating > 0.0 {
                    format!(" • Deflect `{}`", fmt_num(d.deflection_rating))
                } else {
                    String::new()
                },
            ),
            true,
        )
        .field(
            "💥 Max Hit Taken",
            format!(
                "Phys `{}` • Fire `{}` • Cold `{}` • Light `{}` • Chaos `{}`",
                fmt_num(d.max_hit.physical),
                fmt_num(d.max_hit.fire),
                fmt_num(d.max_hit.cold),
                fmt_num(d.max_hit.lightning),
                if d.max_hit.chaos.is_infinite() {
                    "Immune".to_string()
                } else {
                    fmt_num(d.max_hit.chaos)
                },
            ),
            false,
        )
        .field(
            "🔥 Resistances",
            format!(
                "Fire `{:.0}%` (+{:.0}) • Cold `{:.0}%` (+{:.0}) • Light `{:.0}%` (+{:.0}) • Chaos `{}`",
                d.resists.fire,
                d.resists.fire_overcap,
                d.resists.cold,
                d.resists.cold_overcap,
                d.resists.lightning,
                d.resists.lightning_overcap,
                if d.resists.chaos_immune {
                    "CI".to_string()
                } else {
                    format!("{:.0}%", d.resists.chaos)
                },
            ),
            false,
        );

    // Spirit / Aura reservation breakdown
    let spirit_text = if d.reservations.is_empty() {
        format!(
            "Spirit: `{:.0} / {:.0}` ({:.0} free) — No persistent buffs detected",
            d.spirit_reserved, d.spirit_total, d.spirit_unreserved
        )
    } else {
        let list: Vec<String> = d
            .reservations
            .iter()
            .map(|r| format!("{} (`{:.0}`)", r.skill_name, r.spirit_reserved))
            .collect();
        format!(
            "Spirit: `{:.0} / {:.0}` (**{:.0} free**)\n{}",
            d.spirit_reserved,
            d.spirit_total,
            d.spirit_unreserved,
            list.join(" • ")
        )
    };
    embed = embed.field("✨ Spirit & Auras", spirit_text, false);

    if let Some(url) = source_url {
        embed = embed.url(url);
    }
    embed = with_thumbnail(embed, thumbnail_url);

    let criticals = audit
        .findings
        .iter()
        .filter(|f| f.severity == AuditSeverity::Critical)
        .count();
    embed.footer(CreateEmbedFooter::new(format!(
        "PoR Rust Engine • Audit Score: {}/100 ({} critical) • Run /audit for details",
        audit.score, criticals
    )))
}

/// Build the `/sim` item upgrade delta Discord embed.
pub fn sim_embed(sim: &SimResult, thumbnail_url: Option<&str>) -> CreateEmbed {
    let color = if sim.pinnacle_dps_delta.diff > 0.0 && sim.ehp_delta.diff >= 0.0 {
        Color::DARK_GREEN
    } else if sim.pinnacle_dps_delta.diff < 0.0 && sim.ehp_delta.diff < 0.0 {
        Color::RED
    } else {
        Color::BLURPLE
    };

    let embed = CreateEmbed::new()
        .title(format!("🧪 Item Sim — [{}]", sim.slot))
        .description(format!(
            "**Replaced:** `{}`\n**With:** `{}`",
            sim.previous_item.as_deref().unwrap_or("(empty)"),
            sim.new_item
        ))
        .color(color)
        .field("⚔️ Pinnacle DPS", fmt_delta(&sim.pinnacle_dps_delta), true)
        .field("🛡️ True EHP", fmt_delta(&sim.ehp_delta), true)
        .field("💥 Phys Max Hit", fmt_delta(&sim.phys_max_hit_delta), true)
        .field("🌈 Ele Max Hit", fmt_delta(&sim.ele_max_hit_delta), true)
        .field(
            "❤️ Pools & Spirit",
            format!(
                "Life `{:+.0}` • ES `{:+.0}` • Spirit `{:+.0}`",
                sim.life_delta.diff, sim.es_delta.diff, sim.spirit_delta.diff
            ),
            false,
        )
        .field(
            "🔥 Resistance Deltas",
            format!(
                "Fire `{:+.0}%` • Cold `{:+.0}%` • Light `{:+.0}%` • Chaos `{:+.0}%`",
                sim.fire_res_delta, sim.cold_res_delta, sim.lightning_res_delta, sim.chaos_res_delta
            ),
            false,
        )
        .footer(CreateEmbedFooter::new("PoR Rust Engine • /sim"));
    with_thumbnail(embed, thumbnail_url)
}

fn with_thumbnail(embed: CreateEmbed, url: Option<&str>) -> CreateEmbed {
    match url {
        Some(u) => embed.thumbnail(u),
        None => embed,
    }
}

/// `/item` artwork card.
pub fn art_embed(art: &ArtRef, item_class: &str, image_url: &str) -> CreateEmbed {
    let (kind, color) = match art.source {
        ArtSource::Unique => ("Unique", Color::from_rgb(175, 96, 37)),
        ArtSource::Base => ("Base Type", Color::from_rgb(200, 200, 200)),
        ArtSource::Gem => ("Skill Gem", Color::from_rgb(27, 162, 155)),
    };
    let mut desc = format!("**{kind}**");
    if !item_class.is_empty() {
        desc.push_str(&format!(" • {item_class}"));
    }
    if art.source != ArtSource::Gem {
        desc.push_str(&format!(" • {}×{} cells", art.width, art.height));
    }
    CreateEmbed::new()
        .title(&art.matched_name)
        .description(desc)
        .image(image_url)
        .color(color)
        .footer(CreateEmbedFooter::new("Art via RePoE • PoR"))
}

/// Build the `/compare` side-by-side diff Discord embed.
pub fn compare_embed(cmp: &BuildComparison) -> CreateEmbed {
    let mut embed = CreateEmbed::new()
        .title("⚖️ Side-by-Side Build Diff")
        .description(format!(
            "**Left:** Lv{} {} ({})\n**Right:** Lv{} {} ({})",
            cmp.left.level,
            cmp.left.ascendancy_name,
            cmp.left.offence.main_skill_name,
            cmp.right.level,
            cmp.right.ascendancy_name,
            cmp.right.offence.main_skill_name,
        ))
        .color(Color::TEAL)
        .field("⚔️ Pinnacle DPS", fmt_delta(&cmp.pinnacle_dps), true)
        .field("🛡️ True EHP", fmt_delta(&cmp.total_ehp), true)
        .field("💥 Phys Max Hit", fmt_delta(&cmp.phys_max_hit), true)
        .field(
            "❤️ Pools & Tree",
            format!(
                "Life `{:+.0}` • ES `{:+.0}` • Spirit `{:+.0}` • Passives `{:+}`",
                cmp.life.diff,
                cmp.energy_shield.diff,
                cmp.spirit_unreserved.diff,
                cmp.passive_points_delta
            ),
            false,
        );

    if !cmp.keystones_added.is_empty() || !cmp.keystones_removed.is_empty() {
        let mut ks_lines = Vec::new();
        if !cmp.keystones_added.is_empty() {
            ks_lines.push(format!("➕ {}", cmp.keystones_added.join(", ")));
        }
        if !cmp.keystones_removed.is_empty() {
            ks_lines.push(format!("➖ {}", cmp.keystones_removed.join(", ")));
        }
        embed = embed.field("🌟 Keystone Changes", ks_lines.join("\n"), false);
    }

    if !cmp.gear_diffs.is_empty() {
        let lines: Vec<String> = cmp
            .gear_diffs
            .iter()
            .take(8)
            .map(|g| {
                format!(
                    "**{}**: `{}` → `{}`",
                    g.slot,
                    g.left_item.as_deref().unwrap_or("(empty)"),
                    g.right_item.as_deref().unwrap_or("(empty)")
                )
            })
            .collect();
        let extra = if cmp.gear_diffs.len() > 8 {
            format!("\n*…and {} more slot(s)*", cmp.gear_diffs.len() - 8)
        } else {
            String::new()
        };
        embed = embed.field(
            format!("🎒 Gear Changes ({})", cmp.gear_diffs.len()),
            format!("{}{}", lines.join("\n"), extra),
            false,
        );
    }

    embed.footer(CreateEmbedFooter::new("PoR Rust Engine • /compare"))
}

/// Build the `/audit` lint & sanity check Discord embed.
pub fn audit_embed(report: &BuildReport, audit: &AuditReport) -> CreateEmbed {
    let color = if audit.score >= 85 {
        Color::DARK_GREEN
    } else if audit.score >= 60 {
        Color::GOLD
    } else {
        Color::RED
    };

    let mut embed = CreateEmbed::new()
        .title(format!(
            "🩺 Build Audit — Lv{} {} (Score: {}/100)",
            report.level, report.ascendancy_name, audit.score
        ))
        .color(color);

    if audit.findings.is_empty() {
        embed = embed.description("✅ **Clean build!** No common traps or sanity issues detected.");
    } else {
        let mut lines = Vec::new();
        for f in audit.findings.iter().take(10) {
            lines.push(format!(
                "{} **{}**\n> {}",
                f.severity.emoji(),
                f.title,
                f.detail
            ));
        }
        embed = embed.description(lines.join("\n\n"));
    }

    embed.footer(CreateEmbedFooter::new("PoR Rust Engine • /audit"))
}
