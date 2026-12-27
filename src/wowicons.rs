//! Picks a WoW game icon for an addon from what it is. Port of `renderer/src/icons.ts`.
//! Icons are served by Wowhead's CDN.

use std::sync::OnceLock;

use regex::Regex;

use crate::model::AddonView;

pub const CDN: &str = "https://wow.zamimg.com/images/wow/icons/large/";

// Rules are checked in order against the addon's name, folder, repo and description;
// the first match wins. Anything unmatched gets a stable pick from FALLBACKS.
const RULES: &[(&str, &str)] = &[
    (r"damage|dps|meter|recount|skada|details|combat log|parser", "ability_warrior_endlessrage"),
    (r"\bboss|encounter|\bdbm\b|bigwigs|deadly|\btimers?\b|alert|warning", "achievement_boss_ragnaros"),
    (r"threat|tank|aggro|taunt", "ability_warrior_defensivestance"),
    (r"heal|cleric|restoration|clique|click.?cast", "spell_holy_flashheal"),
    (r"bag|inventory|bank|baganator|bagnon|syndicator|sort|stash|warehouse", "inv_misc_bag_08"),
    (r"auction|gold|money|price|vendor|currency|trade|market|auctionator|tsm", "inv_misc_coin_02"),
    (r"\bmap|quest|minimap|waypoint|travel|\broute|\bzone|herebedragons", "inv_misc_map_01"),
    (r"aura|buff|debuff|weakaura|cooldown|\bprocs?\b|tracker|\bicons?\b", "spell_nature_lightning"),
    (r"nameplate|plater|unit ?frame|raid ?frame|health ?bar|castbar|plates", "inv_misc_head_dragon_01"),
    (r"chat|whisper|message|social|friend|guild|channel|emote|prat|glass", "inv_letter_15"),
    (r"tooltip|inspect|\bgear|item ?level|equip|character|paperdoll|\bstats?\b", "inv_misc_spyglass_02"),
    (r"mythic|keystone|dungeon|m\+|challenge|affix|group finder|lfg|instance", "achievement_challengemode_gold"),
    (r"pvp|arena|battleground|honor|duel", "achievement_arena_2v2_1"),
    (r"\bmounts?\b|\bpets?\b|collect|transmog|appearance|\btoys?\b|wardrobe|battle ?pet", "ability_mount_ridinghorse"),
    (r"profession|craft|recipe|enchant|gather|herb|mining|engineer|tradeskill", "inv_misc_gear_01"),
    (r"talent|\bspec|\bbuild|loadout|\bclass|rotation|spellbook|hekili", "inv_misc_book_09"),
    (r"achievement|progress|reputation|renown|collection", "achievement_general"),
    (r"sound|audio|music|voice|volume", "inv_misc_horn_01"),
    (r"macro|keybind|\bbinds?\b|\bbars?\b|action ?bar|bartender|dominos|\bbutton", "inv_misc_key_03"),
    (r"elvui|\bui\b|interface|layout|\bskin|theme|\bfonts?\b|texture|\bmedia\b|edit ?mode|frame", "inv_misc_gem_diamond_02"),
    (r"\blib|\bapi\b|\bace\d?\b|framework|\bcore\b|shared|embed|compat", "inv_misc_rune_01"),
    (r"weakauras|plugin|module|addon|manager|options|config|setting", "trade_engineering"),
];

const FALLBACKS: &[&str] = &[
    "inv_misc_book_09",
    "inv_misc_gem_01",
    "inv_misc_rune_06",
    "inv_misc_orb_01",
    "spell_arcane_arcane01",
    "inv_misc_eye_01",
    "inv_scroll_03",
    "inv_misc_toy_02",
    "spell_holy_magicalsentry",
    "inv_misc_questionmark",
];

fn rules() -> &'static [(Regex, &'static str)] {
    static R: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    R.get_or_init(|| RULES.iter().map(|(p, i)| (Regex::new(&format!("(?i){p}")).expect("valid rule"), *i)).collect())
}

fn hash(s: &str) -> u32 {
    s.encode_utf16().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32))
}

/// Icon assigned by what the addon is (ignores any icon set in the .toc).
pub fn assigned_icon(a: &AddonView) -> &'static str {
    // What the addon is called is a stronger signal than what its description mentions.
    let by_name = format!("{} {} {}", a.name, a.folder, a.repo.as_deref().unwrap_or(""));
    if let Some((_, icon)) = rules().iter().find(|(re, _)| re.is_match(&by_name)) {
        return icon;
    }
    if let Some((_, icon)) = rules().iter().find(|(re, _)| re.is_match(&a.notes)) {
        return icon;
    }
    FALLBACKS[hash(&a.folder.to_lowercase()) as usize % FALLBACKS.len()]
}

/// Icons to try in order: the author's own WoW icon (if the .toc sets one), then ours; the repo
/// owner's avatar last, as a fallback when the CDN is unreachable.
pub fn candidate_urls(a: &AddonView) -> Vec<String> {
    let mut names: Vec<String> = a.wow_icon.iter().cloned().collect();
    let ours = assigned_icon(a).to_owned();
    if !names.contains(&ours) {
        names.push(ours);
    }
    let mut urls: Vec<String> = names.iter().map(|n| format!("{CDN}{n}.jpg")).collect();
    if let Some(owner) = a.repo.as_deref().or(a.github_hint.as_deref()).and_then(|r| r.split('/').next()) {
        urls.push(format!("https://github.com/{owner}.png?size=96"));
    }
    urls
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Source, Status};

    fn addon(name: &str, notes: &str) -> AddonView {
        AddonView {
            key: name.into(),
            folder: name.into(),
            folders: vec![name.into()],
            name: name.into(),
            author: String::new(),
            version: String::new(),
            notes: notes.into(),
            wow_icon: None,
            github_hint: None,
            link_id: None,
            source: Source::Auto,
            repo: None,
            installed_tag: None,
            latest_tag: None,
            latest_published: None,
            last_checked: None,
            status: Status::Unlinked,
            error: None,
        }
    }

    #[test]
    fn names_beat_descriptions() {
        assert_eq!(assigned_icon(&addon("Details", "boss timers")), "ability_warrior_endlessrage");
        assert_eq!(assigned_icon(&addon("Zzz", "a damage meter")), "ability_warrior_endlessrage");
        assert!(FALLBACKS.contains(&assigned_icon(&addon("Qwxz", ""))));
    }
}
