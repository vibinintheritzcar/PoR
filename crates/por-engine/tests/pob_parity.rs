//! Parity tests against PathOfBuilding-PoE2's own formulas.
//!
//! Every expected number below is derived by hand from upstream PoB2 source, cited per
//! test, so a failure means the engine diverged from PoB, not that a snapshot drifted:
//! - base pools: `Modules/CalcSetup.lua` (`life_per_level` 12 + 16, `mana_per_level` 4 + 30,
//!   `base_evasion_rating` 7, resistance penalty from Config, default -60)
//! - attribute bonuses: `Modules/CalcPerform.lua` (2 Life per Str, 2 Mana per Int)
//! - pool totals: `Modules/CalcDefence.lua` (`round((base + extra) * (1 + inc/100) * more)`)
//! - quest rewards: `Data/QuestRewards.lua` + `Modules/ConfigOptions.lua` (fixed rewards on)
//! - class attributes: `TreeData/0_5/tree.json`

use por_data::GameData;
use por_engine::{BuildEngine, BuildReport};
use por_pob::parse_pob_xml;

fn eval(xml: &str) -> BuildReport {
    let doc = parse_pob_xml(xml).expect("valid PoB XML");
    BuildEngine::new(&GameData::builtin()).evaluate(&doc)
}

fn build_xml(class: &str, level: u32, items: &str, slots: &str, config: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="{level}" className="{class}" ascendClassName="None" mainSocketGroup="1"/>
    <Items activeItemSet="1">
{items}
        <ItemSet id="1">
{slots}
        </ItemSet>
    </Items>
    <Config activeConfigSet="1">
        <ConfigSet id="1">
{config}
        </ConfigSet>
    </Config>
</PathOfBuilding2>"#
    )
}

const LIFE_MANA_RING: &str = r#"        <Item id="1">
Rarity: RARE
Test Band
Iron Ring
Implicits: 0
+100 to maximum Life
+50 to maximum Mana
        </Item>"#;
const RING_SLOT: &str = r#"            <Slot name="Ring 1" itemId="1"/>"#;

#[test]
fn level_1_warrior_naked() {
    // Warrior: 15 Str / 7 Dex / 7 Int.
    let r = eval(&build_xml("Warrior", 1, "", "", ""));
    let d = &r.defence;
    assert_eq!((d.strength, d.dexterity, d.intelligence), (15.0, 7.0, 7.0));
    // Life: (12*1 + 16) + 2*15 + 20 (Act 1 Candlemass) = 78; * 1.05 (Interlude 2) = 81.9 -> 82
    assert_eq!(d.life, 82.0);
    // Mana: (4*1 + 30) + 2*7 = 48; * 1.05 (Act 4 Silent Hall) = 50.4 -> 50
    assert_eq!(d.mana, 50.0);
    // Spirit: 30 + 30 + 40 from quests (PoB2 counts them at any level by default).
    assert_eq!(d.spirit_total, 100.0);
    assert_eq!(d.evasion, 7.0);
    // Elemental: -60 penalty + 10 quest each; chaos 0.
    assert_eq!(
        (d.resists.fire, d.resists.cold, d.resists.lightning, d.resists.chaos),
        (-50.0, -50.0, -50.0, 0.0)
    );
}

#[test]
fn level_90_witch_with_ring() {
    // Witch: 7 Str / 7 Dex / 15 Int.
    let r = eval(&build_xml("Witch", 90, LIFE_MANA_RING, RING_SLOT, ""));
    let d = &r.defence;
    // Life: (12*90 + 16) + 2*7 + 20 + 100 = 1230; * 1.05 = 1291.5 -> round -> 1292
    assert_eq!(d.life, 1292.0);
    // Mana: (4*90 + 30) + 2*15 + 50 = 470; * 1.05 = 493.5 -> round -> 494
    assert_eq!(d.mana, 494.0);
    assert_eq!(d.spirit_total, 100.0);
}

#[test]
fn config_resistance_penalty_and_quest_choices() {
    let config = r#"            <Input name="resistancePenalty" number="-30"/>
            <Input name="questAct 1ClearfellBeira" boolean="false"/>
            <Input name="questAct 4Halls Of The DeadNgamahu's Test" string="+5% to Fire Resistance"/>
            <Input name="questAct 4Eye of HinekoraTribal Medicine" string="30% increased Global Armour, Evasion and Energy Shield"/>
            <Input name="questInterlude 3Kriar VillageLythara" boolean="false"/>"#;
    let r = eval(&build_xml("Witch", 90, "", "", config));
    let d = &r.defence;
    // Cold: -30 penalty, Beira (+10% cold) unchecked.
    assert_eq!(d.resists.cold, -30.0);
    // Fire: -30 + 10 (Blackjaw) + 5 (Ngamahu choice).
    assert_eq!(d.resists.fire, -15.0);
    // Lightning: -30 + 10.
    assert_eq!(d.resists.lightning, -20.0);
    // Evasion: 7 base * 1.30 = 9.1 -> 9
    assert_eq!(d.evasion, 9.0);
    // Spirit: Lythara (+40) unchecked.
    assert_eq!(d.spirit_total, 60.0);
}

#[test]
fn evade_and_deflect_formulas() {
    use por_engine::defence::{deflect_chance, monster_hit_chance};
    // monsterHitChance = round((1 - 0.95*E / (E + 4*A)) * 100), clamped 5..100
    // E=1000, A=2114 (level 82): 1 - 950/9456 = 0.89953... -> 90
    assert_eq!(monster_hit_chance(1000.0, 2114.0), 90.0);
    // E=50000: 1 - 47500/58456 = 0.18742... -> 19
    assert_eq!(monster_hit_chance(50000.0, 2114.0), 19.0);
    // Huge evasion floors at 5%.
    assert_eq!(monster_hit_chance(1e9, 2114.0), 5.0);
    // deflectChance = clamp(100 - round(A/(A + D*0.12)*150 - 50), 0, 95)
    // D=5000, A=2114: 2114/2714*150 - 50 = 66.83... -> 67 -> 33
    assert_eq!(deflect_chance(5000.0, 2114.0), 33.0);
    assert_eq!(deflect_chance(0.0, 2114.0), 0.0);
}

#[test]
fn pinnacle_enemy_uses_level_82_accuracy() {
    let chest = r#"        <Item id="1">
Rarity: RARE
Test Coat
Sleek Jacket
Evasion Rating: 993
Implicits: 0
        </Item>"#;
    let slot = r#"            <Slot name="Body Armour" itemId="1"/>"#;
    // Default enemy is a Pinnacle boss at level 82 (accuracy 2114), regardless of
    // character level. Evasion 7 + 993 = 1000 -> hit chance 90% -> evade 10%.
    let r = eval(&build_xml("Ranger", 95, chest, slot, ""));
    assert_eq!(r.defence.evasion, 1000.0);
    assert_eq!(r.defence.evade_chance, 10.0);

    // Config "Enemy Level" 1 (accuracy 32): 1 - 950/1128 = 0.1578 -> 16% hit -> 84% evade.
    let cfg = r#"            <Input name="enemyLevel" number="1"/>"#;
    let r = eval(&build_xml("Ranger", 95, chest, slot, cfg));
    assert_eq!(r.defence.evade_chance, 84.0);
}
