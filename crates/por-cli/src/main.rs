use std::fs;
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use por_data::{
    GameData, ImageCache, ImageFormat, SyncConfig, build_art_index, compile_pob2_upstream,
    sync_upstream_data,
};
use por_engine::{BuildEngine, compare_builds, simulate_item_upgrade};
use por_pob::load_build;

#[derive(Parser)]
#[command(
    name = "por",
    about = "Path of Rust (PoR) — Lightweight Rust Path of Building 2 CLI & Engine"
)]
struct Cli {
    /// Directory containing synced PoB2 / RePoE game data cache
    #[arg(long, default_value = "data_cache")]
    data_dir: PathBuf,

    /// Emit raw JSON output instead of formatted terminal summaries
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Decode and evaluate a PoB2 link (pobb.in, maxroll, pastebin) or raw PoB code
    Inspect {
        /// PoB2 URL or raw share code
        build: String,
    },
    /// Simulate equipping a Ctrl+C trade item into a PoB2 build (/sim)
    Sim {
        /// PoB2 URL or raw share code
        build: String,
        /// Path to a text file containing the Ctrl+C item text (or pass raw text with --item-text)
        #[arg(long)]
        item_file: Option<PathBuf>,
        /// Raw Ctrl+C item text inline
        #[arg(long)]
        item_text: Option<String>,
        /// Optional explicit slot override (e.g. "Weapon 1", "Ring 2", "Body Armour")
        #[arg(long)]
        slot: Option<String>,
    },
    /// Side-by-side comparison of two PoB2 builds (/compare)
    Compare {
        /// Baseline PoB2 URL or raw share code
        left: String,
        /// Target PoB2 URL or raw share code
        right: String,
    },
    /// Run build lint / sanity checks (/audit)
    Audit {
        /// PoB2 URL or raw share code
        build: String,
    },
    /// Sync upstream PoE2 data from PathOfBuilding-PoE2 and RePoE
    Sync {
        /// PoB2 TreeData version folder (e.g. "0_5", "0_4")
        #[arg(long, default_value = "0_5")]
        tree_version: String,
    },
    /// Item / unique / skill gem artwork from RePoE
    Art {
        #[command(subcommand)]
        action: ArtCommand,
    },
    /// Compile all Lua Skills & Bases from a local PathOfBuilding-PoE2 checkout into JSON snapshots
    CompileData {
        /// Path to local PathOfBuilding-PoE2 repository root
        #[arg(long, default_value = "data_cache/pob2-upstream")]
        pob2_dir: PathBuf,
    },
}

#[derive(Subcommand)]
enum ArtCommand {
    /// Resolve the image URL for an item (unique name, base type, or magic item name) or gem
    Lookup {
        /// Item / unique / gem name, e.g. "Astramentis", "Iron Ring", "Fireball"
        name: String,
        /// Base type, if the name is a rare's generated name
        #[arg(long)]
        base: Option<String>,
        /// Image format
        #[arg(long, value_enum, default_value = "png")]
        format: CliImageFormat,
    },
    /// Search the art index by substring
    Search {
        query: String,
        #[arg(long, default_value_t = 15)]
        limit: usize,
    },
    /// Download images for every indexed item into a local cache (for self-hosting)
    Prefetch {
        /// Destination directory (defaults to <data-dir>/images)
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "webp")]
        format: CliImageFormat,
        /// Only prefetch uniques (fast)
        #[arg(long)]
        uniques_only: bool,
        /// Concurrent downloads
        #[arg(long, default_value_t = 16)]
        concurrency: usize,
    },
    /// Rebuild the art index from RePoE and write it to a file
    /// (use `--out crates/por-data/data/item_art.json` to refresh the built-in snapshot)
    Snapshot {
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum CliImageFormat {
    Png,
    Webp,
}

impl From<CliImageFormat> for ImageFormat {
    fn from(f: CliImageFormat) -> Self {
        match f {
            CliImageFormat::Png => ImageFormat::Png,
            CliImageFormat::Webp => ImageFormat::Webp,
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn".into()),
        )
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::CompileData { pob2_dir } => {
            println!(
                "Compiling PoB2 Lua data from {} into {}...",
                pob2_dir.display(),
                cli.data_dir.display()
            );
            let rep = compile_pob2_upstream(&pob2_dir, &cli.data_dir)?;
            println!(
                "Compiled {} active skills, {} support gems, {} base items!",
                rep.active_skills_compiled, rep.support_gems_compiled, rep.base_items_compiled
            );
        }
        Commands::Sync { tree_version } => {
            let cfg = SyncConfig {
                cache_dir: cli.data_dir,
                pob2_tree_version: tree_version,
                fetch_repoe_gems: true,
                fetch_item_art: true,
            };
            println!("Syncing PoE2 data into {}...", cfg.cache_dir.display());
            let report = sync_upstream_data(&cfg).await?;
            println!(
                "Synced passive tree: {} ({:.1} KB)",
                report.tree_path.display(),
                report.tree_bytes as f64 / 1024.0
            );
            if let Some(p) = report.repoe_gems_path {
                println!(
                    "Synced RePoE gems:   {} ({:.1} KB)",
                    p.display(),
                    report.repoe_gems_bytes as f64 / 1024.0
                );
            }
            if let Some(p) = report.item_art_path {
                let (b, u, g) = report.item_art_counts;
                println!(
                    "Synced item art:     {} ({b} bases, {u} uniques, {g} gems; RePoE {})",
                    p.display(),
                    report.repoe_version.as_deref().unwrap_or("unknown version")
                );
            }
        }
        Commands::Art { action } => run_art(action, &cli.data_dir, cli.json).await?,
        Commands::Inspect { build } => {
            let data = GameData::load_or_builtin(&cli.data_dir);
            let doc = load_build(&build).await?;
            let report = BuildEngine::new(&data).evaluate(&doc);
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print_report(&report);
            }
        }
        Commands::Sim {
            build,
            item_file,
            item_text,
            slot,
        } => {
            let raw_item = if let Some(path) = item_file {
                fs::read_to_string(path)?
            } else if let Some(txt) = item_text {
                txt
            } else {
                return Err("Provide either --item-file or --item-text".into());
            };
            let data = GameData::load_or_builtin(&cli.data_dir);
            let doc = load_build(&build).await?;
            let sim = simulate_item_upgrade(&doc, &data, &raw_item, slot.as_deref())?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&sim)?);
            } else {
                println!(
                    "=== Item Sim [{}] ===\nReplaced: {} -> {}\nPinnacle DPS: {:.0} -> {:.0} ({:+.1}%)\nTrue EHP:     {:.0} -> {:.0} ({:+.1}%)\nPhys Max Hit: {:.0} -> {:.0} ({:+.1}%)\nLife / ES:    {:+.0} Life | {:+.0} ES\nSpirit:       {:+.0}\nResists:      Fire {:+.0}% | Cold {:+.0}% | Light {:+.0}% | Chaos {:+.0}%",
                    sim.slot,
                    sim.previous_item.as_deref().unwrap_or("(empty)"),
                    sim.new_item,
                    sim.pinnacle_dps_delta.before,
                    sim.pinnacle_dps_delta.after,
                    sim.pinnacle_dps_delta.pct_change,
                    sim.ehp_delta.before,
                    sim.ehp_delta.after,
                    sim.ehp_delta.pct_change,
                    sim.phys_max_hit_delta.before,
                    sim.phys_max_hit_delta.after,
                    sim.phys_max_hit_delta.pct_change,
                    sim.life_delta.diff,
                    sim.es_delta.diff,
                    sim.spirit_delta.diff,
                    sim.fire_res_delta,
                    sim.cold_res_delta,
                    sim.lightning_res_delta,
                    sim.chaos_res_delta,
                );
            }
        }
        Commands::Compare { left, right } => {
            let data = GameData::load_or_builtin(&cli.data_dir);
            let left_doc = load_build(&left).await?;
            let right_doc = load_build(&right).await?;
            let cmp = compare_builds(&left_doc, &right_doc, &data);
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&cmp)?);
            } else {
                println!(
                    "=== Build Compare ===\nLeft:  Lv{} {} ({})\nRight: Lv{} {} ({})\nPinnacle DPS: {:.0} -> {:.0} ({:+.1}%)\nTrue EHP:     {:.0} -> {:.0} ({:+.1}%)\nPhys Max Hit: {:.0} -> {:.0} ({:+.1}%)\nPassives:     {:+}",
                    cmp.left.level,
                    cmp.left.ascendancy_name,
                    cmp.left.offence.main_skill_name,
                    cmp.right.level,
                    cmp.right.ascendancy_name,
                    cmp.right.offence.main_skill_name,
                    cmp.pinnacle_dps.before,
                    cmp.pinnacle_dps.after,
                    cmp.pinnacle_dps.pct_change,
                    cmp.total_ehp.before,
                    cmp.total_ehp.after,
                    cmp.total_ehp.pct_change,
                    cmp.phys_max_hit.before,
                    cmp.phys_max_hit.after,
                    cmp.phys_max_hit.pct_change,
                    cmp.passive_points_delta
                );
                if !cmp.keystones_added.is_empty() {
                    println!("Keystones +:  {}", cmp.keystones_added.join(", "));
                }
                if !cmp.keystones_removed.is_empty() {
                    println!("Keystones -:  {}", cmp.keystones_removed.join(", "));
                }
                if !cmp.gear_diffs.is_empty() {
                    println!("Gear Changes ({}):", cmp.gear_diffs.len());
                    for g in &cmp.gear_diffs {
                        println!(
                            "  [{}] {} -> {}",
                            g.slot,
                            g.left_item.as_deref().unwrap_or("(empty)"),
                            g.right_item.as_deref().unwrap_or("(empty)")
                        );
                    }
                }
            }
        }
        Commands::Audit { build } => {
            let data = GameData::load_or_builtin(&cli.data_dir);
            let doc = load_build(&build).await?;
            let report = BuildEngine::new(&data).evaluate(&doc);
            let audit = por_engine::audit_build_with_data(&doc, &report, Some(&data));
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&audit)?);
            } else {
                println!("=== Build Audit (Score: {}/100) ===", audit.score);
                if audit.findings.is_empty() {
                    println!("No issues detected!");
                } else {
                    for f in &audit.findings {
                        println!("{} [{}] {}\n    {}", f.severity.emoji(), f.severity.label(), f.title, f.detail);
                    }
                }
            }
        }
    }

    Ok(())
}

fn print_report(r: &por_engine::BuildReport) {
    let d = &r.defence;
    let o = &r.offence;
    let title = if r.ascendancy_name.is_empty() {
        r.class_name.clone()
    } else {
        format!("{} ({})", r.ascendancy_name, r.class_name)
    };
    println!("=== Lv{} {} ===", r.level, title);
    println!(
        "Main Skill:   {} (Lv{}, {} supports)",
        o.main_skill_name, o.main_skill_level, o.support_count
    );
    println!(
        "Pinnacle DPS: {:.0} (Hit: {:.0}, DoT: {:.0}) | {:.2}/s | Crit: {:.1}% ({:.0}%)",
        o.combined_pinnacle_dps,
        o.pinnacle_boss_dps,
        o.dot_dps,
        o.attacks_or_casts_per_sec,
        o.crit_chance_pct,
        o.crit_multiplier_pct
    );
    println!(
        "Pools:        Life {:.0} | ES {:.0} | Mana {:.0} | Spirit {:.0}/{:.0} ({:.0} free)",
        d.life, d.energy_shield, d.mana, d.spirit_reserved, d.spirit_total, d.spirit_unreserved
    );
    println!(
        "Defences:     True EHP {:.0} | Armour {:.0} | Evasion {:.0} ({:.0}%) | Block {:.0}%",
        d.total_ehp, d.armour, d.evasion, d.evade_chance, d.block_chance
    );
    println!(
        "Max Hit:      Phys {:.0} | Fire {:.0} | Cold {:.0} | Light {:.0} | Chaos {}",
        d.max_hit.physical,
        d.max_hit.fire,
        d.max_hit.cold,
        d.max_hit.lightning,
        if d.max_hit.chaos.is_infinite() {
            "Immune".into()
        } else {
            format!("{:.0}", d.max_hit.chaos)
        }
    );
    println!(
        "Resistances:  Fire {:.0}% (+{:.0}) | Cold {:.0}% (+{:.0}) | Light {:.0}% (+{:.0}) | Chaos {}",
        d.resists.fire,
        d.resists.fire_overcap,
        d.resists.cold,
        d.resists.cold_overcap,
        d.resists.lightning,
        d.resists.lightning_overcap,
        if d.resists.chaos_immune {
            "CI".into()
        } else {
            format!("{:.0}%", d.resists.chaos)
        }
    );
    if !d.reservations.is_empty() {
        let list: Vec<String> = d
            .reservations
            .iter()
            .map(|res| format!("{} ({:.0} Spirit)", res.skill_name, res.spirit_reserved))
            .collect();
        println!("Spirit Buffs: {}", list.join(", "));
    }
    if !r.oracle_diffs.is_empty() {
        println!("PoB XML Oracle Comparison:");
        for od in &r.oracle_diffs {
            println!(
                "  {:<15} PoR={:<10.1} PoB={:<10.1} ({:+.1}%)",
                od.stat_name, od.engine_value, od.pob_xml_value, od.delta_pct
            );
        }
    }
}

async fn run_art(
    action: ArtCommand,
    data_dir: &std::path::Path,
    json: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let base_url = std::env::var("POR_IMAGE_BASE_URL")
        .unwrap_or_else(|_| por_data::REPOE_POE2_BASE_URL.to_string());
    match action {
        ArtCommand::Lookup { name, base, format } => {
            let data = GameData::load_or_builtin(data_dir);
            let art = match &base {
                Some(b) => data.art.resolve(por_data::ItemArtQuery {
                    name: &name,
                    base_type: b,
                    is_unique: data.art.uniques.contains_key(&name.to_ascii_lowercase()),
                }),
                None => data
                    .art
                    .resolve_name(&name)
                    .or_else(|| data.art.gem_icon(&name)),
            };
            match art {
                Some(a) if json => println!("{}", serde_json::to_string_pretty(&a)?),
                Some(a) => println!(
                    "{} ({:?}, {}x{}): {}",
                    a.matched_name,
                    a.source,
                    a.width,
                    a.height,
                    a.url(&base_url, format.into())
                ),
                None => {
                    eprintln!("No art found for '{name}'");
                    std::process::exit(1);
                }
            }
        }
        ArtCommand::Search { query, limit } => {
            let data = GameData::load_or_builtin(data_dir);
            let hits = data.art.search(&query, limit);
            if json {
                println!("{}", serde_json::to_string_pretty(&hits)?);
            } else {
                for a in hits {
                    println!(
                        "{:<8} {:<40} {}",
                        format!("{:?}", a.source),
                        a.matched_name,
                        a.art
                    );
                }
            }
        }
        ArtCommand::Prefetch {
            out,
            format,
            uniques_only,
            concurrency,
        } => {
            let data = GameData::load_or_builtin(data_dir);
            let out = out.unwrap_or_else(|| data_dir.join("images"));
            let cache = std::sync::Arc::new(ImageCache::new(&out)?);
            let format: ImageFormat = format.into();
            let mut entries: Vec<&por_data::ArtEntry> = data.art.uniques.values().collect();
            if !uniques_only {
                entries.extend(data.art.bases.values());
                entries.extend(data.art.gems.values());
            }
            let mut paths: Vec<String> = entries
                .iter()
                .map(|e| format!("{}.{}", e.art, format.extension()))
                .collect();
            paths.sort();
            paths.dedup();
            println!(
                "Prefetching {} images into {}...",
                paths.len(),
                out.display()
            );
            let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(concurrency.max(1)));
            let mut tasks = tokio::task::JoinSet::new();
            for p in paths {
                let cache = cache.clone();
                let permit = sem.clone().acquire_owned().await?;
                tasks.spawn(async move {
                    let r = cache.get(&p).await;
                    drop(permit);
                    (p, r)
                });
            }
            let (mut ok, mut missing, mut failed) = (0usize, 0usize, 0usize);
            while let Some(res) = tasks.join_next().await {
                match res? {
                    (_, Ok(Some(_))) => ok += 1,
                    (p, Ok(None)) => {
                        missing += 1;
                        tracing::warn!(path = %p, "not hosted upstream");
                    }
                    (p, Err(err)) => {
                        failed += 1;
                        tracing::warn!(path = %p, %err, "download failed");
                    }
                }
            }
            println!("Done: {ok} cached, {missing} missing upstream, {failed} failed.");
        }
        ArtCommand::Snapshot { out } => {
            let client = reqwest_client()?;
            let index = build_art_index(&client, None).await?;
            index.save_json(&out)?;
            println!(
                "Wrote {} ({} bases, {} uniques, {} gems; RePoE {})",
                out.display(),
                index.bases.len(),
                index.uniques.len(),
                index.gems.len(),
                index.version
            );
        }
    }
    Ok(())
}

fn reqwest_client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .user_agent("PoR/0.1 (Path of Rust PoE2 Data Sync)")
        .build()
}
