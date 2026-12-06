//! Campaign quest rewards, applied the way PoB2 applies them.
//!
//! PoB2 exposes each quest reward as a Config tab option (`Modules/ConfigOptions.lua`,
//! `addQuestModsRewardsConfigOptions`):
//! - fixed rewards ("+30 to Spirit") are checkboxes that default to **on**;
//! - choose-one rewards ("+5 to Strength" or "+5% to Fire Resistance") are lists that
//!   default to **None**.
//!
//! The config key is `"quest" .. Description .. Area .. Info`; a saved build stores
//! `<Input name="questAct 1ClearfellBeira" boolean="false"/>` when a reward is unchecked,
//! or `string="<option text>"` when an option is chosen.
//!
//! Table ported from PathOfBuilding-PoE2 `src/Data/QuestRewards.lua` (entries with
//! `useConfig = true`; weapon-set passive point rewards are not config options).

use std::collections::BTreeMap;

use por_pob::ConfigValue;

use crate::mod_db::Modifier;
use crate::mod_parser::parse_mod_line;

#[derive(Debug, Clone, Copy)]
pub struct QuestReward {
    pub act: u8,
    pub description: &'static str,
    pub area: &'static str,
    pub info: &'static str,
    /// Fixed reward (enabled by default).
    pub stat: Option<&'static str>,
    /// Choose-one reward options (none chosen by default).
    pub options: &'static [&'static str],
}

impl QuestReward {
    /// PoB2 config key for this reward.
    pub fn config_key(&self) -> String {
        format!("quest{}{}{}", self.description, self.area, self.info)
    }
}

pub const QUEST_REWARDS: &[QuestReward] = &[
    QuestReward { act: 1, description: "Act 1", area: "Clearfell", info: "Beira", stat: Some("+10% to Cold Resistance"), options: &[] },
    QuestReward { act: 1, description: "Act 1", area: "Freythorn", info: "King In The Mists", stat: Some("+30 to Spirit"), options: &[] },
    QuestReward { act: 1, description: "Act 1", area: "Ogham Manor", info: "Candlemass", stat: Some("+20 to maximum Life"), options: &[] },
    QuestReward { act: 2, description: "Act 2", area: "Valley of the Titans", info: "Medallion", stat: None, options: &["30% increased Charm Charges Gained\n+1 Charm Slot", "30% increased Charm Effect Duration\n+1 Charm Slot"] },
    QuestReward { act: 2, description: "Act 2", area: "Spires of Deshar", info: "Sisters of Garukhan Shrine", stat: Some("+10% to Lightning Resistance"), options: &[] },
    QuestReward { act: 3, description: "Act 3", area: "Azak Bog", info: "Ignagduk", stat: Some("+30 to Spirit"), options: &[] },
    QuestReward { act: 3, description: "Act 3", area: "Venom Crypts", info: "Venom Draught", stat: None, options: &["25% increased Stun Threshold", "30% increased Elemental Ailment Threshold", "25% increased Mana Regeneration Rate"] },
    QuestReward { act: 3, description: "Act 3", area: "Jiquani's Machinarium", info: "Blackjaw", stat: Some("+10% to Fire Resistance"), options: &[] },
    QuestReward { act: 4, description: "Act 4", area: "Eye of Hinekora", info: "Silent Hall", stat: Some("5% increased Maximum Mana"), options: &[] },
    QuestReward { act: 4, description: "Act 4", area: "Eye of Hinekora", info: "Tribal Medicine", stat: None, options: &["30% increased Global Armour, Evasion and Energy Shield", "+15% of Armour also applies to Elemental Damage\nGain Deflection Rating equal to 12% of Evasion Rating\n12% faster start of Energy Shield Recharge"] },
    QuestReward { act: 4, description: "Act 4", area: "Halls Of The Dead", info: "Tawhoa's Test", stat: None, options: &["+5 to Dexterity", "+5% to Lightning Resistance"] },
    QuestReward { act: 4, description: "Act 4", area: "Halls Of The Dead", info: "Tasalio's Test", stat: None, options: &["+5 to Intelligence", "+5% to Cold Resistance"] },
    QuestReward { act: 4, description: "Act 4", area: "Halls Of The Dead", info: "Ngamahu's Test", stat: None, options: &["+5 to Strength", "+5% to Fire Resistance"] },
    QuestReward { act: 4, description: "Act 4", area: "Abandoned Prison", info: "Goddess of Justice", stat: None, options: &["30% increased Life Recovery from Flasks", "30% increased Mana Recovery from Flasks"] },
    QuestReward { act: 5, description: "Interlude 2", area: "Khari Crossing", info: "Molten Shrine", stat: Some("5% increased maximum Life"), options: &[] },
    QuestReward { act: 5, description: "Interlude 2", area: "Qimah", info: "Seven Pillars", stat: None, options: &["+5% to all Elemental Resistances", "3% increased Movement Speed", "15% increased Global Armour, Evasion and Energy Shield", "20% increased Presence Area Of Effect", "12% increased Cooldown Recovery Rate", "+5 to all Attributes", "5% increased Experience Gain\n-5% to all Elemental Resistances\n3% reduced Movement Speed\n15% reduced Global Armour, Evasion and Energy Shield\n20% reduced Presence Area Of Effect\n12% reduced Cooldown Recovery Rate\n5% reduced Attributes"] },
    QuestReward { act: 5, description: "Interlude 3", area: "Kriar Village", info: "Lythara", stat: Some("+40 to Spirit"), options: &[] },
];

/// Normalise option text for comparison: PoB stores multi-line options as `"a\n\tb"`.
fn normalise(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Modifiers granted by quest rewards for a build's active config.
pub fn quest_reward_mods(config: &BTreeMap<String, ConfigValue>) -> Vec<Modifier> {
    let mut mods = Vec::new();
    for quest in QUEST_REWARDS {
        let key = quest.config_key();
        let source = format!("Quest:{}: {}", quest.description, quest.area);
        let text: Option<String> = if let Some(stat) = quest.stat {
            let enabled = !matches!(config.get(&key), Some(ConfigValue::Bool(false)));
            enabled.then(|| stat.to_string())
        } else {
            match config.get(&key) {
                Some(ConfigValue::String(chosen)) => {
                    let chosen = normalise(chosen);
                    quest
                        .options
                        .iter()
                        .find(|o| normalise(o) == chosen)
                        .map(|o| o.to_string())
                }
                _ => None,
            }
        };
        if let Some(text) = text {
            for line in text.lines() {
                mods.extend(parse_mod_line(line.trim(), &source));
            }
        }
    }
    mods
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum(mods: &[Modifier], name: &str) -> f64 {
        mods.iter().filter(|m| m.name == name).map(|m| m.value).sum()
    }

    /// Quest lines for mechanics the engine does not model yet (charms, flask recovery,
    /// cooldowns, presence, thresholds, experience). Anything else must parse.
    const NOT_MODELLED: &[&str] = &[
        "30% increased Charm Charges Gained",
        "30% increased Charm Effect Duration",
        "+1 Charm Slot",
        "25% increased Stun Threshold",
        "30% increased Elemental Ailment Threshold",
        "+15% of Armour also applies to Elemental Damage",
        "12% faster start of Energy Shield Recharge",
        "30% increased Life Recovery from Flasks",
        "30% increased Mana Recovery from Flasks",
        "20% increased Presence Area Of Effect",
        "20% reduced Presence Area Of Effect",
        "12% increased Cooldown Recovery Rate",
        "12% reduced Cooldown Recovery Rate",
        "5% increased Experience Gain",
    ];

    #[test]
    fn every_quest_line_parses() {
        let mut missing = Vec::new();
        for q in QUEST_REWARDS {
            for text in q.stat.iter().chain(q.options.iter()) {
                for line in text.lines() {
                    if parse_mod_line(line, "test").is_empty() && !NOT_MODELLED.contains(&line) {
                        missing.push(line);
                    }
                }
            }
        }
        assert!(missing.is_empty(), "quest lines not understood: {missing:#?}");
    }

    #[test]
    fn defaults_match_pob2() {
        let mods = quest_reward_mods(&BTreeMap::new());
        assert_eq!(sum(&mods, "Spirit"), 100.0);
        assert_eq!(sum(&mods, "FireResist"), 10.0);
        assert_eq!(sum(&mods, "ColdResist"), 10.0);
        assert_eq!(sum(&mods, "LightningResist"), 10.0);
        assert_eq!(sum(&mods, "Life"), 25.0, "+20 flat life and 5% increased life");
    }

    #[test]
    fn config_can_disable_and_choose() {
        let mut cfg = BTreeMap::new();
        cfg.insert("questAct 1ClearfellBeira".to_string(), ConfigValue::Bool(false));
        cfg.insert(
            "questAct 4Halls Of The DeadNgamahu's Test".to_string(),
            ConfigValue::String("+5% to Fire Resistance".into()),
        );
        cfg.insert(
            "questAct 2Valley of the TitansMedallion".to_string(),
            ConfigValue::String("30% increased Charm Charges Gained\n\t+1 Charm Slot".into()),
        );
        let mods = quest_reward_mods(&cfg);
        assert_eq!(sum(&mods, "ColdResist"), 0.0);
        assert_eq!(sum(&mods, "FireResist"), 15.0);
    }

    #[test]
    fn global_defences_option_applies_to_all_three() {
        let mut cfg = BTreeMap::new();
        cfg.insert(
            "questAct 4Eye of HinekoraTribal Medicine".to_string(),
            ConfigValue::String("30% increased Global Armour, Evasion and Energy Shield".into()),
        );
        let mods = quest_reward_mods(&cfg);
        for stat in ["Armour", "Evasion", "EnergyShield"] {
            assert_eq!(sum(&mods, stat), 30.0, "{stat}");
        }
    }
}
