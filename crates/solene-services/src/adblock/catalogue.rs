//! Filter lists people can switch on. Only addresses and descriptions live
//! here; the lists themselves are always downloaded.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Ads,
    Privacy,
    Security,
    Annoyances,
    /// Repairs pages that other lists break.
    Fixes,
    Regional,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilterList {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: Category,
    pub url: &'static str,
    pub homepage: &'static str,
    pub licence: &'static str,
    /// Language codes, or `zh`-like codes that also cover variants. Empty for
    /// lists that are not regional.
    pub languages: &'static [&'static str],
    /// On for everyone from the first start.
    pub default: bool,
}

const EASYLIST: &str = "GPL-3.0-or-later or CC BY-SA 3.0-or-later";
const EASYLIST_HOME: &str = "https://easylist.to/";
const UBLOCK: &str = "GPL-3.0";
const UBLOCK_HOME: &str = "https://github.com/uBlockOrigin/uAssets";
const ADGUARD: &str = "GPL-3.0";
const ADGUARD_HOME: &str = "https://github.com/AdguardTeam/AdGuardFilters";

struct Base<'a> {
    id: &'a str,
    name: &'a str,
    url: &'a str,
    homepage: &'a str,
    licence: &'a str,
}

const fn general(
    base: Base<'static>,
    category: Category,
    default: bool,
    description: &'static str,
) -> FilterList {
    FilterList {
        id: base.id,
        name: base.name,
        description,
        category,
        url: base.url,
        homepage: base.homepage,
        licence: base.licence,
        languages: &[],
        default,
    }
}

const fn regional(
    base: Base<'static>,
    languages: &'static [&'static str],
    description: &'static str,
) -> FilterList {
    FilterList {
        languages,
        ..general(base, Category::Regional, false, description)
    }
}

const fn base(
    id: &'static str,
    name: &'static str,
    url: &'static str,
    homepage: &'static str,
    licence: &'static str,
) -> Base<'static> {
    Base {
        id,
        name,
        url,
        homepage,
        licence,
    }
}

/// Every address was fetched once on 29 December 2026.
pub const CATALOGUE: &[FilterList] = &[
    general(
        base(
            "easylist",
            "EasyList",
            "https://easylist.to/easylist/easylist.txt",
            EASYLIST_HOME,
            EASYLIST,
        ),
        Category::Ads,
        true,
        "Removes most ads on international sites.",
    ),
    general(
        base(
            "ublock-filters",
            "uBlock filters",
            "https://ublockorigin.github.io/uAssets/filters/filters.min.txt",
            UBLOCK_HOME,
            UBLOCK,
        ),
        Category::Ads,
        true,
        "Adds to EasyList, mostly against sites that evade it.",
    ),
    general(
        base(
            "peter-lowe",
            "Peter Lowe's ad and tracking server list",
            "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=1&mimetype=plaintext",
            "https://pgl.yoyo.org/adservers/",
            "McRae General Public License",
        ),
        Category::Ads,
        true,
        "A small list of ad and tracking servers.",
    ),
    general(
        base(
            "easyprivacy",
            "EasyPrivacy",
            "https://easylist.to/easylist/easyprivacy.txt",
            EASYLIST_HOME,
            EASYLIST,
        ),
        Category::Privacy,
        true,
        "Stops trackers and analytics.",
    ),
    general(
        base(
            "ublock-privacy",
            "uBlock filters: privacy",
            "https://ublockorigin.github.io/uAssets/filters/privacy.min.txt",
            UBLOCK_HOME,
            UBLOCK,
        ),
        Category::Privacy,
        true,
        "Adds to EasyPrivacy.",
    ),
    general(
        base(
            "ublock-badware",
            "uBlock filters: badware risks",
            "https://ublockorigin.github.io/uAssets/filters/badware.min.txt",
            UBLOCK_HOME,
            UBLOCK,
        ),
        Category::Security,
        true,
        "Blocks sites known for malware, scams and fake downloads.",
    ),
    general(
        base(
            "ublock-unbreak",
            "uBlock filters: unbreak",
            "https://ublockorigin.github.io/uAssets/filters/unbreak.min.txt",
            UBLOCK_HOME,
            UBLOCK,
        ),
        Category::Fixes,
        true,
        "Repairs sites that other lists break.",
    ),
    general(
        base(
            "ublock-quick-fixes",
            "uBlock filters: quick fixes",
            "https://ublockorigin.github.io/uAssets/filters/quick-fixes.min.txt",
            UBLOCK_HOME,
            UBLOCK,
        ),
        Category::Fixes,
        true,
        "Fast repairs, updated twice a day.",
    ),
    general(
        base(
            "fanboy-annoyances",
            "Fanboy's Annoyance List",
            "https://secure.fanboy.co.nz/fanboy-annoyance.txt",
            "https://www.fanboy.co.nz/",
            "CC BY 3.0",
        ),
        Category::Annoyances,
        false,
        "Hides pop-ups, cookie notices, social buttons and other clutter. Includes the two Fanboy lists below.",
    ),
    general(
        base(
            "fanboy-cookies",
            "EasyList Cookie List",
            "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt",
            "https://www.fanboy.co.nz/",
            "CC BY 3.0",
        ),
        Category::Annoyances,
        false,
        "Hides cookie notices.",
    ),
    general(
        base(
            "fanboy-social",
            "Fanboy's Social Blocking List",
            "https://easylist.to/easylist/fanboy-social.txt",
            EASYLIST_HOME,
            EASYLIST,
        ),
        Category::Annoyances,
        false,
        "Removes social media buttons and widgets.",
    ),
    general(
        base(
            "ublock-cookies",
            "uBlock filters: cookie notices",
            "https://ublockorigin.github.io/uAssets/filters/annoyances-cookies.txt",
            UBLOCK_HOME,
            UBLOCK,
        ),
        Category::Annoyances,
        false,
        "Answers or hides cookie notices that need more than hiding.",
    ),
    regional(
        base(
            "easylist-dutch",
            "EasyList Dutch",
            "https://easylist-downloads.adblockplus.org/easylistdutch.txt",
            EASYLIST_HOME,
            EASYLIST,
        ),
        &["nl"],
        "Dutch and Flemish sites.",
    ),
    regional(
        base(
            "adguard-dutch",
            "AdGuard Dutch",
            "https://filters.adtidy.org/extension/ublock/filters/8.txt",
            ADGUARD_HOME,
            ADGUARD,
        ),
        &["nl"],
        "Dutch and Flemish sites, adds to EasyList Dutch.",
    ),
    regional(
        base(
            "easylist-germany",
            "EasyList Germany",
            "https://easylist.to/easylistgermany/easylistgermany.txt",
            EASYLIST_HOME,
            EASYLIST,
        ),
        &["de"],
        "German, Austrian and Swiss sites.",
    ),
    regional(
        base(
            "liste-fr",
            "Liste FR",
            "https://easylist-downloads.adblockplus.org/liste_fr.txt",
            "https://forums.lanik.us/viewforum.php?f=91",
            "CC BY-SA 3.0",
        ),
        &["fr"],
        "French sites.",
    ),
    regional(
        base(
            "adguard-french",
            "AdGuard French",
            "https://filters.adtidy.org/extension/ublock/filters/16.txt",
            ADGUARD_HOME,
            ADGUARD,
        ),
        &["fr"],
        "French sites, adds to Liste FR.",
    ),
    regional(
        base(
            "easylist-spanish",
            "EasyList Spanish",
            "https://easylist-downloads.adblockplus.org/easylistspanish.txt",
            EASYLIST_HOME,
            EASYLIST,
        ),
        &["es", "ca", "gl", "eu"],
        "Spanish and Latin American sites.",
    ),
    regional(
        base(
            "adguard-spanish-portuguese",
            "AdGuard Spanish and Portuguese",
            "https://filters.adtidy.org/extension/ublock/filters/9.txt",
            ADGUARD_HOME,
            ADGUARD,
        ),
        &["es", "pt"],
        "Spanish, Portuguese and Latin American sites.",
    ),
    regional(
        base(
            "easylist-italy",
            "EasyList Italy",
            "https://easylist-downloads.adblockplus.org/easylistitaly.txt",
            EASYLIST_HOME,
            EASYLIST,
        ),
        &["it"],
        "Italian sites.",
    ),
    regional(
        base(
            "easylist-polish",
            "EasyList Polish",
            "https://easylist-downloads.adblockplus.org/easylistpolish.txt",
            EASYLIST_HOME,
            EASYLIST,
        ),
        &["pl"],
        "Polish sites.",
    ),
    regional(
        base(
            "easylist-portuguese",
            "EasyList Portuguese",
            "https://easylist-downloads.adblockplus.org/easylistportuguese.txt",
            EASYLIST_HOME,
            EASYLIST,
        ),
        &["pt"],
        "Portuguese and Brazilian sites.",
    ),
    regional(
        base(
            "ru-adlist",
            "RU AdList",
            "https://easylist-downloads.adblockplus.org/advblock.txt",
            "https://forums.lanik.us/viewforum.php?f=102",
            "CC BY 3.0",
        ),
        &["ru", "be", "kk", "uz"],
        "Russian, Ukrainian, Kazakh and Uzbek sites.",
    ),
    regional(
        base(
            "ukrainian",
            "Ukrainian Ad Filter",
            "https://raw.githubusercontent.com/ukrainianfilters/lists/main/ads/ads.txt",
            "https://github.com/ukrainianfilters/lists",
            "GPL-3.0",
        ),
        &["uk"],
        "Ukrainian sites.",
    ),
    regional(
        base(
            "nordic",
            "Dandelion Sprout's Nordic filters",
            "https://raw.githubusercontent.com/DandelionSprout/adfilt/master/NorwegianList.txt",
            "https://github.com/DandelionSprout/adfilt",
            "Dandelicence",
        ),
        &["nb", "nn", "no", "da", "is", "fo"],
        "Norwegian, Danish, Icelandic and Faroese sites.",
    ),
    regional(
        base(
            "frellwit-swedish",
            "Frellwit's Swedish Filter",
            "https://raw.githubusercontent.com/lassekongo83/Frellwits-filter-lists/master/Frellwits-Swedish-Filter.txt",
            "https://github.com/lassekongo83/Frellwits-filter-lists",
            "GPL-3.0",
        ),
        &["sv"],
        "Swedish sites.",
    ),
    regional(
        base(
            "finland",
            "Adblock List for Finland",
            "https://raw.githubusercontent.com/finnish-easylist-addition/finnish-easylist-addition/gh-pages/Finland_adb.txt",
            "https://github.com/finnish-easylist-addition/finnish-easylist-addition",
            "Unlicense",
        ),
        &["fi"],
        "Finnish sites.",
    ),
    regional(
        base(
            "easylist-china",
            "EasyList China",
            "https://easylist-downloads.adblockplus.org/easylistchina.txt",
            "https://github.com/easylist/easylistchina",
            EASYLIST,
        ),
        &["zh"],
        "Chinese sites.",
    ),
    regional(
        base(
            "adguard-chinese",
            "AdGuard Chinese",
            "https://filters.adtidy.org/extension/ublock/filters/224.txt",
            ADGUARD_HOME,
            ADGUARD,
        ),
        &["zh"],
        "Chinese sites, adds to EasyList China.",
    ),
    regional(
        base(
            "adguard-japanese",
            "AdGuard Japanese",
            "https://filters.adtidy.org/extension/ublock/filters/7.txt",
            ADGUARD_HOME,
            ADGUARD,
        ),
        &["ja"],
        "Japanese sites.",
    ),
    regional(
        base(
            "list-kr",
            "List-KR",
            "https://cdn.jsdelivr.net/npm/@list-kr/filterslists@latest/dist/filterslist-uBlockOrigin-classic.txt",
            "https://github.com/List-KR/List-KR",
            "GPL-3.0",
        ),
        &["ko"],
        "Korean sites.",
    ),
    regional(
        base(
            "adguard-turkish",
            "AdGuard Turkish",
            "https://filters.adtidy.org/extension/ublock/filters/13.txt",
            ADGUARD_HOME,
            ADGUARD,
        ),
        &["tr"],
        "Turkish sites.",
    ),
    regional(
        base(
            "czech-slovak",
            "EasyList Czech and Slovak",
            "https://raw.githubusercontent.com/tomasko126/easylistczechandslovak/master/filters.txt",
            "https://github.com/tomasko126/easylistczechandslovak",
            "CC BY-SA 4.0",
        ),
        &["cs", "sk"],
        "Czech and Slovak sites.",
    ),
    regional(
        base(
            "hufilter",
            "hufilter",
            "https://cdn.jsdelivr.net/gh/hufilter/hufilter@gh-pages/hufilter-ublock.txt",
            "https://hufilter.hu",
            "CC BY 4.0",
        ),
        &["hu"],
        "Hungarian sites.",
    ),
    regional(
        base(
            "greek",
            "Greek AdBlock Filter",
            "https://www.void.gr/kargig/void-gr-filters.txt",
            "https://github.com/kargig/greek-adblockplus-filter",
            "CC BY-SA 4.0",
        ),
        &["el"],
        "Greek sites.",
    ),
    regional(
        base(
            "bulgarian",
            "Bulgarian adblock list",
            "https://stanev.org/abp/adblock_bg.txt",
            "https://stanev.org/abp",
            "Not stated",
        ),
        &["bg"],
        "Bulgarian sites.",
    ),
    regional(
        base(
            "lithuania",
            "EasyList Lithuania",
            "https://raw.githubusercontent.com/EasyList-Lithuania/easylist_lithuania/master/easylistlithuania.txt",
            "https://github.com/EasyList-Lithuania/easylist_lithuania",
            "GPL-3.0",
        ),
        &["lt"],
        "Lithuanian sites.",
    ),
    regional(
        base(
            "latvian",
            "Latvian List",
            "https://raw.githubusercontent.com/Latvian-List/adblock-latvian/master/lists/latvian-list.txt",
            "https://github.com/Latvian-List/adblock-latvian",
            "CC BY-SA 4.0",
        ),
        &["lv"],
        "Latvian sites.",
    ),
    regional(
        base(
            "estonian",
            "Estonian list",
            "https://ubo-et.lepik.io/list.txt",
            "https://github.com/sander85/uBO-et",
            "CC0 1.0",
        ),
        &["et"],
        "Estonian sites.",
    ),
    regional(
        base(
            "liste-ar",
            "Liste AR",
            "https://easylist-downloads.adblockplus.org/Liste_AR.txt",
            "https://easylist.to/pages/other-supplementary-filter-lists-and-easylist-variants.html",
            "CC BY-SA 3.0",
        ),
        &["ar"],
        "Arabic sites.",
    ),
    regional(
        base(
            "easylist-hebrew",
            "EasyList Hebrew",
            "https://easylist-downloads.adblockplus.org/israellist.txt",
            "https://github.com/easylist/EasyListHebrew",
            EASYLIST,
        ),
        &["he", "iw"],
        "Hebrew sites.",
    ),
    regional(
        base(
            "indian",
            "IndianList",
            "https://easylist-downloads.adblockplus.org/indianlist.txt",
            EASYLIST_HOME,
            EASYLIST,
        ),
        &[
            "hi", "bn", "ta", "te", "mr", "gu", "kn", "ml", "pa", "ur", "ne", "si",
        ],
        "Indian, Bangladeshi, Nepali and Sri Lankan sites.",
    ),
    regional(
        base(
            "abpindo",
            "ABPindo",
            "https://raw.githubusercontent.com/ABPindo/indonesianadblockrules/master/subscriptions/abpindo.txt",
            "https://github.com/ABPindo/indonesianadblockrules",
            "See the homepage",
        ),
        &["id", "ms"],
        "Indonesian and Malaysian sites.",
    ),
    regional(
        base(
            "abpvn",
            "ABPVN List",
            "https://raw.githubusercontent.com/abpvn/abpvn/master/filter/abpvn_ublock.txt",
            "https://abpvn.com/",
            "GPL-3.0",
        ),
        &["vi"],
        "Vietnamese sites.",
    ),
];

pub fn find_list(id: &str) -> Option<&'static FilterList> {
    CATALOGUE.iter().find(|list| list.id == id)
}

/// Lists for a first start: the general ones, plus regional ones for the
/// user's languages, given as locale names such as `nl_NL.UTF-8`.
pub fn default_selection(locales: &[&str]) -> Vec<&'static str> {
    let languages: Vec<String> = locales
        .iter()
        .map(|locale| {
            let end = locale.find(['_', '-', '.', '@']).unwrap_or(locale.len());
            locale[..end].to_ascii_lowercase()
        })
        .collect();
    let speaks = |list: &FilterList| {
        languages
            .iter()
            .any(|l| list.languages.contains(&l.as_str()))
    };
    CATALOGUE
        .iter()
        .filter(|list| list.default || speaks(list))
        .map(|list| list.id)
        .collect()
}

/// The user's locales, most important first.
pub fn system_locales() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        let value = std::env::var(name).unwrap_or_default();
        for locale in value.split(':').filter(|locale| !locale.is_empty()) {
            if !out.iter().any(|known| known == locale) {
                out.push(locale.to_string());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn entries_are_complete() {
        let mut ids = HashSet::new();
        let mut urls = HashSet::new();
        for list in CATALOGUE {
            assert!(ids.insert(list.id) && urls.insert(list.url), "{}", list.id);
            assert!(
                list.id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            );
            assert!(list.url.starts_with("https://") && list.homepage.starts_with("https://"));
            assert!(!list.licence.is_empty() && !list.description.is_empty());
            assert_eq!(
                list.category == Category::Regional,
                !list.languages.is_empty(),
                "{}",
                list.id
            );
        }
    }

    #[test]
    fn selection_follows_the_language() {
        let english = default_selection(&["en_GB.UTF-8"]);
        assert!(english.contains(&"easylist") && english.contains(&"easyprivacy"));
        assert!(
            english
                .iter()
                .all(|id| find_list(id).unwrap().category != Category::Regional)
        );
        let dutch = default_selection(&["nl_NL.UTF-8", "en"]);
        assert!(dutch.contains(&"easylist-dutch"));
        assert_eq!(default_selection(&["C", "POSIX", ""]), english);
        for language in [
            "nl", "de", "fr", "es", "it", "pl", "pt", "ru", "nb", "sv", "da", "fi", "zh", "ja",
            "ko", "tr",
        ] {
            assert!(
                default_selection(&[language]).len() > english.len(),
                "{language}"
            );
        }
    }
}
