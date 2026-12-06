use std::path::Path;

use por_data::GameData;
use por_engine::{
    AuditSeverity, BuildEngine, audit_build, audit_build_with_data, compare_builds,
    simulate_item_upgrade,
};
use por_pob::{decode_build, encode_pob_code};

fn sample_starter_xml() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="88" className="Ranger" ascendClassName="Deadeye" mainSocketGroup="1">
        <PlayerStat stat="Life" value="1800"/>
    </Build>
    <Tree activeSpec="1">
        <Spec title="Starter" treeVersion="0_5" classId="1" ascendClassId="1" nodes="2,100,102,111,200,999">
            <Sockets/>
        </Spec>
    </Tree>
    <Skills activeSkillSet="1">
        <SkillSet id="1">
            <Skill enabled="true" includeInFullDPS="true" mainActiveSkill="1" label="Main">
                <Gem nameSpec="Lightning Arrow" skillId="LightningArrowPlayer" level="20" quality="20" enabled="true"/>
                <Gem nameSpec="Martial Tempo" skillId="SupportMartialTempo" level="20" quality="0" enabled="true"/>
                <Gem nameSpec="Primal Armament" skillId="SupportPrimalArmament" level="20" quality="0" enabled="true"/>
            </Skill>
            <Skill enabled="true" label="Heralds">
                <Gem nameSpec="Herald of Ice" skillId="HeraldOfIce" level="20" enabled="true"/>
            </Skill>
            <Skill enabled="true" label="Herald2">
                <Gem nameSpec="Herald of Thunder" skillId="HeraldOfThunder" level="20" enabled="true"/>
            </Skill>
            <Skill enabled="true" label="Wind">
                <Gem nameSpec="Wind Dancer" skillId="WindDancer" level="20" enabled="true"/>
            </Skill>
            <Skill enabled="true" label="Blink">
                <Gem nameSpec="Blink" skillId="Blink" level="20" enabled="true"/>
            </Skill>
        </SkillSet>
    </Skills>
    <Items activeItemSet="1">
        <Item id="1">
Rarity: RARE
Starter Bow
Shortbow
Physical Damage: 85-160
Attacks per Second: 1.35
Critical Hit Chance: 5.50%
Implicits: 0
+80% increased Physical Damage
        </Item>
        <Item id="2">
Rarity: RARE
Starter Chest
Leather Vest
Evasion Rating: 420
Implicits: 0
+85 to maximum Life
+35% to Fire Resistance
+30% to Cold Resistance
        </Item>
        <ItemSet id="1">
            <Slot name="Weapon 1" itemId="1"/>
            <Slot name="Body Armour" itemId="2"/>
        </ItemSet>
    </Items>
    <Config activeConfigSet="1">
        <ConfigSet id="1">
            <Input name="enemyIsBoss" string="Pinnacle"/>
        </ConfigSet>
    </Config>
</PathOfBuilding2>"#
}

fn sample_endgame_xml() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="95" className="Ranger" ascendClassName="Deadeye" mainSocketGroup="1"/>
    <Tree activeSpec="1">
        <Spec title="Endgame" treeVersion="0_5" classId="1" ascendClassId="1" nodes="2,100,102,110,111,122,200">
            <Sockets>
                <Socket nodeId="200" itemId="3"/>
            </Sockets>
        </Spec>
    </Tree>
    <Skills activeSkillSet="1">
        <SkillSet id="1">
            <Skill enabled="true" includeInFullDPS="true" mainActiveSkill="1" label="Main">
                <Gem nameSpec="Lightning Arrow" skillId="LightningArrowPlayer" level="20" quality="20" enabled="true"/>
                <Gem nameSpec="Martial Tempo" skillId="SupportMartialTempo" level="20" quality="0" enabled="true"/>
                <Gem nameSpec="Primal Armament" skillId="SupportPrimalArmament" level="20" quality="0" enabled="true"/>
                <Gem nameSpec="Lightning Infusion" skillId="SupportLightningInfusion" level="20" quality="0" enabled="true"/>
            </Skill>
            <Skill enabled="true" label="Herald">
                <Gem nameSpec="Herald of Thunder" skillId="HeraldOfThunder" level="20" enabled="true"/>
            </Skill>
            <Skill enabled="true" label="Wind">
                <Gem nameSpec="Wind Dancer" skillId="WindDancer" level="20" enabled="true"/>
            </Skill>
        </SkillSet>
    </Skills>
    <Items activeItemSet="1">
        <Item id="1">
Rarity: RARE
Mirror Bow
Dualstring Bow
Physical Damage: 210-390
Elemental Damage: 60-120
Attacks per Second: 1.58
Critical Hit Chance: 8.50%
Implicits: 0
+4 to Level of all Projectile Skills
        </Item>
        <Item id="2">
Rarity: RARE
Endgame Chest
Sleek Jacket
Evasion Rating: 1450
Energy Shield: 320
Implicits: 0
+140 to maximum Life
+60 to Spirit
+45% to all Elemental Resistances
+42% to Fire Resistance
+42% to Cold Resistance
+42% to Lightning Resistance
+65% to Chaos Resistance
        </Item>
        <Item id="3">
Rarity: RARE
Cobalt Jewel
Emerald
Implicits: 1
Corrupted Blood cannot be inflicted on you
Cannot be Frozen
+15% increased Attack Speed
        </Item>
        <Item id="4">
Rarity: MAGIC
Thawing Charm
Thawing Charm
Implicits: 0
        </Item>
        <Item id="5">
Rarity: RARE
Prismatic Band
Prismatic Ring
Implicits: 1
+15% to all Elemental Resistances
+35% to all Elemental Resistances
+120 to maximum Life
        </Item>
        <ItemSet id="1">
            <Slot name="Weapon 1" itemId="1"/>
            <Slot name="Body Armour" itemId="2"/>
            <Slot name="Charm 1" itemId="4"/>
            <Slot name="Ring 1" itemId="5"/>
        </ItemSet>
    </Items>
    <Config activeConfigSet="1">
        <ConfigSet id="1">
            <Input name="enemyIsBoss" string="Pinnacle"/>
        </ConfigSet>
    </Config>
</PathOfBuilding2>"#
}

fn sample_archmage_spark_xml() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
    <Build level="94" className="Sorceress" ascendClassName="Stormweaver" mainSocketGroup="1"/>
    <Tree activeSpec="1">
        <Spec title="Archmage CI MoM" treeVersion="0_5" classId="3" ascendClassId="1" nodes="4,103,104,112,121"/>
    </Tree>
    <Skills activeSkillSet="1">
        <SkillSet id="1">
            <Skill enabled="true" includeInFullDPS="true" mainActiveSkill="1" label="Spark">
                <Gem nameSpec="Spark" skillId="SparkPlayer" level="20" quality="20" enabled="true"/>
                <Gem nameSpec="Arcane Tempo" skillId="SupportArcaneTempo" level="20" enabled="true"/>
                <Gem nameSpec="Controlled Destruction" skillId="SupportControlledDestruction" level="20" enabled="true"/>
                <Gem nameSpec="Lightning Infusion" skillId="SupportLightningInfusion" level="20" enabled="true"/>
            </Skill>
            <Skill enabled="true" label="Archmage">
                <Gem nameSpec="Archmage" skillId="ArchmagePlayer" level="20" enabled="true"/>
            </Skill>
        </SkillSet>
    </Skills>
    <Items activeItemSet="1">
        <Item id="1">
Rarity: RARE
Mana Wand
Siphoning Wand
Implicits: 0
+160 to maximum Mana
+120% increased Spell Damage
+30% increased Cast Speed
+4 to Level of all Spell Skills
        </Item>
        <Item id="2">
Rarity: RARE
Storm Regalia
Vile Robe
Energy Shield: 750
Implicits: 0
+240 to maximum Mana
+120 to Intelligence
+50 to Spirit
+45% to all Elemental Resistances
+45% to all Elemental Resistances
+45% to all Elemental Resistances
15% of Physical Damage from Hits taken as Lightning Damage
        </Item>
        <ItemSet id="1">
            <Slot name="Weapon 1" itemId="1"/>
            <Slot name="Body Armour" itemId="2"/>
        </ItemSet>
    </Items>
    <Config activeConfigSet="1">
        <ConfigSet id="1">
            <Input name="enemyIsBoss" string="Pinnacle"/>
            <Input name="conditionEnemyShocked" boolean="true"/>
            <Input name="conditionEnemyLightningExposure" boolean="true"/>
        </ConfigSet>
    </Config>
</PathOfBuilding2>"#
}

#[test]
fn end_to_end_eval_sim_compare_and_audit() {
    let data = GameData::builtin();
    let starter_code = encode_pob_code(sample_starter_xml()).unwrap();
    let endgame_code = encode_pob_code(sample_endgame_xml()).unwrap();

    let starter_doc = decode_build(&starter_code).unwrap();
    let endgame_doc = decode_build(&endgame_code).unwrap();

    // 1. Evaluate starter & run /audit
    let engine = BuildEngine::new(&data);
    let starter_report = engine.evaluate(&starter_doc);
    assert_eq!(starter_report.offence.main_skill_name, "Lightning Arrow");
    assert!(starter_report.offence.combined_pinnacle_dps > 0.0);
    // Starter reserves 30 + 30 + 30 + 60 = 150 Spirit vs 100 base -> -50 unreserved
    assert_eq!(starter_report.defence.spirit_reserved, 150.0);
    assert_eq!(starter_report.defence.spirit_unreserved, -50.0);

    let starter_audit = audit_build(&starter_doc, &starter_report);
    let codes: Vec<&str> = starter_audit
        .findings
        .iter()
        .map(|f| f.code.as_str())
        .collect();
    assert!(codes.contains(&"RES_UNCAPPED_FIRE"));
    assert!(codes.contains(&"SPIRIT_OVER_RESERVED"));
    assert!(codes.contains(&"NO_FREEZE_IMMUNITY"));
    assert!(codes.contains(&"NO_CB_BLEED_IMMUNITY"));
    assert!(codes.contains(&"DISCONNECTED_PASSIVES"));
    assert!(codes.contains(&"EMPTY_JEWEL_SOCKETS"));
    assert!(starter_audit.score < 50);

    // 2. Evaluate endgame & verify clean audit
    let endgame_report = engine.evaluate(&endgame_doc);
    let endgame_audit = audit_build_with_data(&endgame_doc, &endgame_report, Some(&data));
    assert!(
        !endgame_audit
            .findings
            .iter()
            .any(|f| f.severity == AuditSeverity::Critical),
        "Endgame build should have no critical findings, got: {:?}",
        endgame_audit.findings
    );

    // 3. /sim — upgrade starter bow with a Ctrl+C trade item
    let trade_bow = r#"Item Class: Bows
Rarity: Rare
Storm Song
Dualstring Bow
--------
Quality: +20% (augmented)
Physical Damage: 185-340 (augmented)
Elemental Damage: 50-110 (augmented)
Critical Hit Chance: 8.00% (augmented)
Attacks per Second: 1.52 (augmented)
--------
Item Level: 82
--------
+3 to Level of all Projectile Skills
+20% to all Elemental Resistances
"#;
    let sim = simulate_item_upgrade(&starter_doc, &data, trade_bow, None).unwrap();
    assert_eq!(sim.slot, "Weapon 1");
    assert!(sim.pinnacle_dps_delta.diff > 0.0);
    assert!(sim.pinnacle_dps_delta.pct_change > 50.0);
    assert_eq!(sim.fire_res_delta, 20.0);

    // 4. /sim — smart Ring 1 vs Ring 2 auto-pick (endgame has Ring 1 occupied and Ring 2 empty -> should pick Ring 2!)
    let trade_ring = r#"Item Class: Rings
Rarity: Rare
Gale Loop
Topaz Ring
--------
+30% to Lightning Resistance
+80 to maximum Life
Adds 15 to 35 Lightning Damage to Attacks
"#;
    let ring_sim = simulate_item_upgrade(&endgame_doc, &data, trade_ring, None).unwrap();
    assert_eq!(ring_sim.slot, "Ring 2");
    assert!(ring_sim.pinnacle_dps_delta.diff > 0.0);

    // 5. /sim — Jewel socket simulation (starter has empty jewel socket #200)
    let trade_jewel = r#"Item Class: Jewels
Rarity: Rare
Glimmering Eye
Emerald
--------
+15% increased Attack Speed
+20% increased Projectile Damage
"#;
    let jewel_sim = simulate_item_upgrade(&starter_doc, &data, trade_jewel, None).unwrap();
    assert!(jewel_sim.slot.contains("Jewel Socket #200"));
    assert!(jewel_sim.pinnacle_dps_delta.diff > 0.0);

    // 6. /compare — starter vs endgame
    let cmp = compare_builds(&starter_doc, &endgame_doc, &data);
    assert!(cmp.pinnacle_dps.diff > 0.0);
    assert!(cmp.total_ehp.diff > 0.0);
    assert_eq!(cmp.keystones_added, vec!["Acrobatics".to_string()]);
    assert!(cmp.gear_diffs.iter().any(|g| g.slot == "Weapon 1"));
    assert!(cmp.gear_diffs.iter().any(|g| g.slot == "Body Armour"));
}

#[test]
fn archmage_spark_ci_mom_per_stat_and_damage_shifting() {
    let data = GameData::builtin();
    let code = encode_pob_code(sample_archmage_spark_xml()).unwrap();
    let doc = decode_build(&code).unwrap();
    let report = BuildEngine::new(&data).evaluate(&doc);

    // CI forces Life = 1 and Chaos Immune
    assert_eq!(report.defence.life, 1.0);
    assert!(report.defence.resists.chaos_immune);
    assert!(report.defence.max_hit.chaos.is_infinite());

    // MoM adds Mana pool to effective hit pool
    assert!(report.defence.mind_over_matter);
    assert_eq!(report.defence.mom_pct, 100.0);
    assert!(report.defence.mana > 1000.0);
    assert!(report.defence.energy_shield > 900.0);

    // Archmage reserves 100 Spirit and scales Spark via `per 100 maximum Mana` Gain as Extra Lightning
    assert_eq!(report.defence.spirit_reserved, 100.0);
    assert_eq!(report.defence.spirit_unreserved, 50.0);
    assert_eq!(report.offence.main_skill_name, "Spark");
    assert_eq!(report.offence.main_skill_level, 24); // 20 + 4 Spell Skills
    assert!(
        report.offence.combined_pinnacle_dps > 10_000.0,
        "Archmage Spark should scale strongly with Mana, got {}",
        report.offence.combined_pinnacle_dps
    );
}

#[test]
fn loads_compiled_upstream_pob2_data_when_present() {
    let cache = Path::new("../../data_cache");
    if !cache.join("compiled_skills.json").exists() {
        return;
    }
    let data = GameData::load_or_builtin(cache);
    assert!(data.tree.nodes.len() > 4000, "Expected real PoB2 tree.json nodes");
    assert!(data.skills.skills.len() > 400, "Expected compiled PoB2 active skills");
    assert!(data.skills.supports.len() > 500, "Expected compiled PoB2 support gems");
    assert!(data.bases.items.len() > 1500, "Expected compiled PoB2 base items");

    // Verify Spark & Lightning Arrow evaluate cleanly using real compiled per-level Lua data!
    let doc = decode_build(&encode_pob_code(sample_archmage_spark_xml()).unwrap()).unwrap();
    let report = BuildEngine::new(&data).evaluate(&doc);
    assert_eq!(report.offence.main_skill_name, "Spark");
    assert!(report.offence.combined_pinnacle_dps > 0.0);
}
