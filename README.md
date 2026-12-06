# PoR — Path of Rust (PoE2 Engine & Discord Bot)

A lightweight, pure-Rust port of **Path of Building for Path of Exile 2** (`por-pob`, `por-data`, `por-engine`) powering a guild Discord bot (`por-bot`), a web UI + JSON API (`por-web`), and a CLI (`por-cli`). All three front-ends call the same engine, so they always agree on every number and item image.

## Workspace Architecture

| Crate | Purpose |
|---|---|
| `crates/por-pob` | PoB2 share code codec (base64url + zlib), build site link extractor/fetcher (`pobb.in`, `maxroll.gg`, `poe.ninja`, `poe2db.tw`, `pastebin.com`, `rentry.co`), PoB2 XML parser, and in-game `Ctrl+C` item parser with automatic slot inference. |
| `crates/por-data` | PoE2 game data layer: passive tree JSON loader, skill & support gem DB, boss combat presets (Standard / Map Boss / Pinnacle / Uber Pinnacle), **item/unique/gem art index + image cache** (`art`), and upstream sync from [PathOfBuilding-PoE2](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2) and [RePoE PoE2](https://repoe-fork.github.io/poe2/). |
| `crates/por-engine` | Pure-Rust PoE2 calculation engine: `ModDB`, natural-language modifier parser, passive tree graph/connectivity solver, Defence/EHP/Max Hit/Spirit reservation calculator, Offence/Pinnacle Boss DPS calculator, PoB XML `<PlayerStat>` oracle parity checker, plus `/sim`, `/compare`, `/audit`, and a shared gear/skill view with resolved item art (`gear`). |
| `crates/por-cli` | Fast terminal CLI (`por`) for local testing, data syncing, and JSON pipelines. |
| `crates/por-bot` | Discord bot (`poise` + `serenity`) with Auto-Embed Build Cards, `/build`, `/sim`, `/compare`, `/audit`, and `/item`. |
| `crates/por-web` | Web UI + JSON API (`axum`): build view with paper-doll gear images, skill gem icons, audit, trade-item sim, art search, and a caching `/img` proxy for RePoE art. |

## Quick Start

### 1. Run the test suite
```bash
cargo test --workspace
```

### 2. Sync or Compile Upstream PoE2 Data (optional — built-in dataset works offline)
```bash
# Quick sync of PoB2 passive tree JSON (4,914 nodes)
cargo run --bin por -- sync --tree-version 0_5

# Full pure-Rust Lua data compilation from PathOfBuilding-PoE2 (492 active skills, 596 supports, 1,769 base items)
git clone --depth 1 https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2.git data_cache/pob2-upstream
cargo run --bin por -- compile-data --pob2-dir data_cache/pob2-upstream
```
`sync` also builds `data_cache/item_art.json` (item, unique and skill-gem art index) from RePoE. A built-in snapshot ships in the binary, so images work without syncing.

This compiles PoB2's upstream `src/Data/Skills/*.lua`, `src/Data/Bases/*.lua`, and `src/TreeData/0_5/tree.json` into fast JSON snapshots in `data_cache/`.

### 3. Use the CLI
```bash
# Inspect a pobb.in link or raw PoB2 code
cargo run --bin por -- inspect https://pobb.in/YOUR_CODE

# Simulate equipping a Ctrl+C trade item
cargo run --bin por -- sim https://pobb.in/YOUR_CODE --item-file item.txt

# Side-by-side diff of two builds
cargo run --bin por -- compare https://pobb.in/STARTER https://pobb.in/ENDGAME

# Audit a build for common traps
cargo run --bin por -- audit https://pobb.in/YOUR_CODE

# Item art: resolve, search, and mirror images locally
cargo run --bin por -- art lookup "Astramentis"
cargo run --bin por -- art lookup "Doom Knuckle" --base "Gold Ring"
cargo run --bin por -- art search ring --limit 10
cargo run --bin por -- art prefetch --format webp        # into data_cache/images
cargo run --bin por -- art snapshot --out crates/por-data/data/item_art.json  # refresh built-in snapshot
```

### 4. Run the Discord Bot
1. Create a Discord application in the Discord Developer Portal, enable the **Message Content Intent** (for Auto-Embed Build Cards), and invite it with `bot` + `applications.commands` scopes.
2. Start the bot:
```bash
export DISCORD_TOKEN="your-bot-token"
# Optional: register slash commands instantly in your guild
export DISCORD_GUILD_ID="123456789012345678"
cargo run --release --bin por-bot
```

### 5. Run the Web UI
```bash
cargo run --release --bin por-web          # http://localhost:8080 (POR_WEB_ADDR to change)
```
Or run bot + web together with `docker compose up --build`.

| Route | Purpose |
|---|---|
| `GET /` | Web UI (paste a build link, or click **Try sample**) |
| `POST /api/build` `{ "pob" }` | Report, audit, equipped gear (with art), skill groups (with gem icons) |
| `POST /api/sim` `{ "pob", "item_text", "slot"? }` | Before/after deltas + the pasted item's art |
| `POST /api/compare` `{ "left", "right" }` | Side-by-side diff |
| `GET /api/art/search?q=&limit=` | Art autocomplete across uniques, bases and gems |
| `GET /api/art/lookup?name=&base=&unique=` | Resolve one item's art |
| `GET /img/Art/...{png,webp}` | Caching proxy for RePoE art (stored under `data_cache/images`) |
| `GET /api/health`, `GET /api/sample` | Liveness + data versions; demo PoB code |

## Item Images

Item art comes from [RePoE PoE2](https://repoe-fork.github.io/poe2/), which exports each base item's, unique's and skill gem's in-game `.dds` texture path and hosts `.png`/`.webp` renders at the same path. `por_data::ArtIndex` maps names to those paths and resolves items in this order:

1. **Unique art** by unique name (Unique/Relic rarity)
2. **Base art** by exact base type, then exact name
3. **Magic items**: longest base name found on word boundaries (`Heavy Wooden Club of the Whale` → `Wooden Club`)

Skill gems resolve by name, including tier-less aliases for PoE2's tiered supports (`Projectile Acceleration` → `Projectile Acceleration I`). Only art that RePoE actually hosts (checked against its `index.json`) is indexed.

`ArtRef::url(base_url, ImageFormat::{Png, Webp})` builds image URLs. The bot uses PNG from RePoE by default; the web UI uses WebP through its own `/img` cache. Set `POR_IMAGE_BASE_URL` to point either one at your own mirror (e.g. the bot at `https://your-por-web/img`).

## Parity with Path of Building

The engine is checked against PathOfBuilding-PoE2's own source in `crates/por-engine/tests/pob_parity.rs`. Each expected value there is worked out by hand from the upstream formula, which is cited in the test, so a failure means a real divergence from PoB. Covered so far:

- Base life/mana per level, attribute bonuses, base evasion, and PoB's rounding of final values
- Campaign quest rewards (`quests.rs`): fixed rewards on by default, choose-one rewards from the build's Config, as in PoB2's Config tab
- Elemental resistance penalty from Config (default −60%, independent of level)
- Enemy level/accuracy (`monsterAccuracyTable`, Pinnacle bosses at level 82), evade chance, and deflect chance

Not yet verified against PoB: offence/DPS, armour vs. hit size in EHP and max hit, reservation, and most item/passive mod wording beyond what the tests touch.

## Discord Bot Features

- **Auto-Embed Build Cards**: Automatically detects `pobb.in`, `maxroll.gg/poe2/pob/`, `poe.ninja/poe2/pob/`, `poe2db.tw/pob/`, `pastebin.com`, and `rentry.co` links in chat and replies with a clean card showing Pinnacle Boss DPS, True EHP, Max Hit, Resistances (+ overcap), Spirit/Aura breakdown, and Audit Score.
- **`/sim`**: Paste a `Ctrl+C` trade item + PoB2 link (with optional slot override) to see exact net Pinnacle DPS, True EHP, Max Hit, Life/ES, Spirit, and Resistance deltas.
- **`/compare`**: Side-by-side build diff highlighting DPS/EHP/Max Hit changes, added/removed Keystones, passive point delta, and changed gear slots.
- **Item art**: Build Cards show the main weapon as a thumbnail, `/sim` shows the pasted item.
- **`/item`**: Look up any unique, base type or skill gem (with autocomplete) and show its art.
- **`/audit`**: Flags uncapped elemental resistances, low/negative chaos resistance, over-reserved Spirit/Mana, missing Freeze / Corrupted Blood / Bleed immunity, disconnected passive points, empty jewel sockets, low hit pool, low attack accuracy, and under-linked main skills.
