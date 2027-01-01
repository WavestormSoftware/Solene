//! Every user-facing setting, described once.
//!
//! The config parser, the config writer, the Settings page, settings search and
//! the command palette all read this list. Adding a setting means adding one
//! entry here and using it.

use std::collections::BTreeMap;

use crate::config::{
    AddressBarLayout, AddressShows, AppearanceMode, Config, Density, SidebarSide, TabsLayout,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Text(String),
    List(Vec<String>),
}

impl Value {
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    fn type_name(&self) -> &'static str {
        match self {
            Self::Bool(_) => "boolean",
            Self::Int(_) => "integer",
            Self::Text(_) => "string",
            Self::List(_) => "array of strings",
        }
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<i64> for Value {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Toggle(bool),
    /// `(stored value, label)`; the first field is the default.
    Choice(&'static str, &'static [(&'static str, &'static str)]),
    Range {
        default: i64,
        min: i64,
        max: i64,
        step: i64,
        unit: &'static str,
    },
    /// Default and placeholder.
    Text(&'static str, &'static str),
    List(&'static [&'static str]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    General,
    Appearance,
    Themes,
    StartPage,
    Toolbar,
    Tabs,
    Search,
    Privacy,
    Passwords,
    Downloads,
    Pages,
    Network,
    Shortcuts,
    About,
}

impl Section {
    pub const ALL: &'static [Self] = &[
        Self::General,
        Self::Appearance,
        Self::Themes,
        Self::StartPage,
        Self::Toolbar,
        Self::Tabs,
        Self::Search,
        Self::Privacy,
        Self::Passwords,
        Self::Downloads,
        Self::Pages,
        Self::Network,
        Self::Shortcuts,
        Self::About,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::Themes => "themes",
            Self::StartPage => "start",
            Self::Toolbar => "toolbar",
            Self::Tabs => "tabs",
            Self::Search => "search",
            Self::Privacy => "privacy",
            Self::Passwords => "passwords",
            Self::Downloads => "downloads",
            Self::Pages => "pages",
            Self::Network => "network",
            Self::Shortcuts => "shortcuts",
            Self::About => "about",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|section| section.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Themes => "Theme creator",
            Self::StartPage => "Start page",
            Self::Toolbar => "Toolbar",
            Self::Tabs => "Tabs",
            Self::Search => "Search",
            Self::Privacy => "Privacy",
            Self::Passwords => "Passwords",
            Self::Downloads => "Downloads",
            Self::Pages => "Pages",
            Self::Network => "Network",
            Self::Shortcuts => "Shortcuts",
            Self::About => "About",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setting {
    /// `table.key` in `solene.toml`.
    pub key: &'static str,
    pub section: Section,
    pub group: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: Kind,
    /// Extra words that search should find.
    pub words: &'static str,
}

const fn s(
    key: &'static str,
    section: Section,
    group: &'static str,
    label: &'static str,
    help: &'static str,
    kind: Kind,
    words: &'static str,
) -> Setting {
    Setting {
        key,
        section,
        group,
        label,
        help,
        kind,
        words,
    }
}

const ASK: Kind = Kind::Choice("ask", &[("ask", "Ask"), ("block", "Block")]);

use Kind::{Choice, List, Range, Text, Toggle};
use Section as S;

#[rustfmt::skip]
pub const SETTINGS: &[Setting] = &[
    s("general.startup", S::General, "Startup", "When Solene opens", "",
        Choice("restore", &[("restore", "Continue where I left off"), ("newtab", "Open the start page"), ("homepage", "Open my homepage")]), "session restore launch"),
    s("general.homepage", S::General, "Startup", "Homepage", "Used by the Home button and at startup if you choose it.", Text("", "https://"), "home page"),
    s("general.last_tab", S::General, "Windows", "Closing the last tab", "",
        Choice("newtab", &[("newtab", "Shows the start page"), ("window", "Closes the window")]), "quit"),
    s("general.confirm_close", S::General, "Windows", "Ask before closing several tabs", "", Toggle(false), "warn quit window"),

    s("general.updates", S::General, "Updates", "New versions of Solene", "Solene looks on GitHub twice a day.",
        Choice("install", &[("install", "Install automatically"), ("tell", "Tell me"), ("off", "Don't look")]), "update upgrade release automatic"),

    s("appearance.mode", S::Appearance, "Theme", "Colors", "",
        Choice("system", &[("system", "Auto"), ("light", "Light"), ("dark", "Dark")]), "dark light mode night"),
    s("appearance.theme", S::Appearance, "Theme", "Theme", "", Text("neutral", ""), "neutral custom creator"),
    s("appearance.accent", S::Appearance, "Theme", "Accent", "Marks links, focus and switches.",
        Choice("sunset", &[("sunset", "Sunset"), ("ocean", "Ocean"), ("forest", "Forest"), ("amethyst", "Amethyst"), ("mono", "Mono")]), "color highlight"),
    s("appearance.density", S::Appearance, "Theme", "Density", "",
        Choice("normal", &[("compact", "Compact"), ("normal", "Normal"), ("roomy", "Roomy")]), "size spacing"),
    s("appearance.site_colors", S::Appearance, "Websites", "Colors from websites", "Subtle adds a hint of the site to your theme. Full continues the page in the window. Turn it off per site in the site panel.",
        Choice("off", &[("off", "Off"), ("subtle", "Subtle"), ("full", "Full")]), "dynamic adaptive tint website theme color match page"),
    s("appearance.site_colors_amount", S::Appearance, "Websites", "Strength", "",
        Range { default: 50, min: 10, max: 100, step: 10, unit: "%" }, "website colors tint amount"),
    s("appearance.site_colors_keep", S::Appearance, "Websites", "Stay light or dark", "A light site doesn't turn a dark theme light, or the other way around. Only its color comes along.",
        Toggle(false), "website colors keep dark mode"),
    s("appearance.site_colors_from", S::Appearance, "Websites", "Take the color from", "",
        Choice("auto", &[("auto", "Automatic"), ("page", "Top of the page"), ("brand", "Main color of the site")]), "website colors brand source"),
    s("appearance.site_colors_accent", S::Appearance, "Websites", "Color switches and highlights too", "",
        Toggle(true), "website colors accent"),
    s("appearance.transparency", S::Appearance, "Window", "Transparency", "Lets your wallpaper shine through the window, never through pages.",
        Choice("off", &[("off", "Off"), ("subtle", "Subtle"), ("strong", "Strong")]), "blur glass wallpaper"),
    s("appearance.transparency_amount", S::Appearance, "Window", "Amount", "",
        Range { default: 50, min: 0, max: 100, step: 5, unit: "%" }, "transparency opacity"),
    s("appearance.motion", S::Appearance, "Window", "Motion", "Reduced keeps fades and drops movement. Your system setting always counts.",
        Choice("full", &[("full", "Full"), ("reduced", "Reduced"), ("off", "Off")]), "animation"),
    s("layout.page_card", S::Appearance, "Window", "Page as a card", "Rounds the page and leaves a small edge around it.", Toggle(true), "rounded corners"),
    s("layout.frameless", S::Appearance, "Window", "Focus mode", "Hides the toolbar and tabs. Move the pointer to their edge of the window to show them.", Toggle(false), "frameless zen hide toolbar sidebar tabs distraction"),

    s("start.background", S::StartPage, "Look", "Background", "The sky follows your local time. It is computed on this computer.",
        Choice("sky", &[("sky", "Sky"), ("plain", "Plain"), ("image", "My image")]), "wallpaper new tab"),
    s("start.image", S::StartPage, "Look", "Image", "", Text("", "Choose an image"), "wallpaper picture"),
    s("start.clock", S::StartPage, "Show", "Clock", "", Toggle(true), "time"),
    s("start.daylight", S::StartPage, "Show", "Sunrise and sunset", "", Toggle(true), "sun"),
    s("start.greeting", S::StartPage, "Show", "Greeting", "", Toggle(false), "good morning"),
    s("start.favorites", S::StartPage, "Show", "Favorites", "", Toggle(true), "favorites shortcuts top sites"),

    s("toolbar.left", S::Toolbar, "Buttons", "Left side", "", List(&["sidebar", "back", "forward", "reload"]), "buttons"),
    s("toolbar.right", S::Toolbar, "Buttons", "Right side", "", List(&["extensions", "downloads", "menu"]), "buttons"),
    s("toolbar.address_bar", S::Toolbar, "Address bar", "Address bar width", "",
        Choice("centered", &[("centered", "Centered"), ("fill", "Full width")]), "url omnibox"),
    s("toolbar.address_shows", S::Toolbar, "Address bar", "Address bar shows", "",
        Choice("host", &[("host", "Site only"), ("full", "Full address")]), "url"),

    s("layout.tabs", S::Tabs, "Layout", "Tabs", "",
        Choice("vertical", &[("vertical", "In the sidebar"), ("horizontal", "On top")]), "vertical horizontal"),
    s("layout.sidebar_side", S::Tabs, "Layout", "Sidebar", "",
        Choice("left", &[("left", "Left"), ("right", "Right")]), "side"),
    s("layout.sidebar_width", S::Tabs, "Layout", "Sidebar width", "", Range { default: 200, min: 160, max: 360, step: 10, unit: "px" }, ""),
    s("layout.collapsed", S::Tabs, "Layout", "Show only icons", "", Toggle(false), "collapse sidebar"),
    s("tabs.new_position", S::Tabs, "Behavior", "New tabs open", "",
        Choice("after", &[("after", "Next to the current tab"), ("end", "At the end")]), ""),
    s("tabs.close_selects", S::Tabs, "Behavior", "After closing a tab, go to", "",
        Choice("recent", &[("recent", "The tab I used before"), ("neighbor", "The next tab")]), ""),
    s("tabs.ctrl_tab", S::Tabs, "Behavior", "Ctrl+Tab goes through tabs", "",
        Choice("recent", &[("recent", "In recent order"), ("order", "In sidebar order")]), "switcher"),
    s("tabs.previews", S::Tabs, "Behavior", "Previews", "A small picture of the page when you point at a tab or use Ctrl+Tab.", Toggle(true), "thumbnail hover card"),
    s("tabs.sleep", S::Tabs, "Memory", "Put unused tabs to sleep", "A sleeping tab uses no memory and loads again when you open it. Tabs that play sound or hold typed text stay awake.", Toggle(true), "hibernate discard memory saver"),
    s("tabs.sleep_after", S::Tabs, "Memory", "Sleep after", "", Range { default: 60, min: 5, max: 720, step: 5, unit: "min" }, "hibernate"),
    s("tabs.sleep_pinned", S::Tabs, "Memory", "Pinned tabs too", "", Toggle(false), "hibernate"),

    s("search.default", S::Search, "Search engine", "Search with", "", Text("duckduckgo", ""), "google bing engine"),
    s("search.suggestions", S::Search, "Suggestions", "Suggestions from the search engine", "Sends what you type to the search engine while you type.", Toggle(false), "autocomplete privacy"),
    s("search.bangs", S::Search, "Suggestions", "Bangs", "Type !w before a search to look it up on Wikipedia, and so on.", Toggle(true), "duckduckgo"),
    s("address.inline_completion", S::Search, "Suggestions", "Complete addresses while typing", "", Toggle(true), "autocomplete"),
    s("address.switch_to_tab", S::Search, "Suggestions", "Suggest open tabs", "", Toggle(true), "switch"),
    s("address.calculator", S::Search, "Suggestions", "Sums and units", "Answers 12 * 7 or 5 miles in km as you type.", Toggle(true), "calculator convert"),

    s("privacy.adblock", S::Privacy, "Ads and trackers", "Block ads and trackers", "Strict also hides cookie notices and other annoyances. It can break a site.",
        Choice("standard", &[("off", "Off"), ("standard", "Standard"), ("strict", "Strict")]), "adblock ublock tracking"),
    s("privacy.adblock_lists", S::Privacy, "Ads and trackers", "Filter lists", "", List(&[]), "easylist"),
    s("privacy.adblock_custom", S::Privacy, "Ads and trackers", "Your own lists", "", List(&[]), "url subscribe"),
    s("privacy.clean_links", S::Privacy, "Ads and trackers", "Remove tracking from copied links", "", Toggle(true), "utm fbclid"),
    s("privacy.gpc", S::Privacy, "Ads and trackers", "Ask sites not to sell my data", "Sends the Global Privacy Control signal.", Toggle(true), "do not track dnt gpc"),
    s("privacy.https", S::Privacy, "Connections", "Secure connections", "",
        Choice("prefer", &[("off", "Don't change"), ("prefer", "Try HTTPS first"), ("always", "Always, warn otherwise")]), "https only"),
    s("privacy.dns", S::Privacy, "Connections", "Look up addresses with", "Encrypted DNS hides which sites you visit from your network.",
        Choice("system", &[("system", "This computer"), ("quad9", "Quad9, encrypted"), ("cloudflare", "Cloudflare, encrypted"), ("custom", "My own server")]), "dns doh dot"),
    s("privacy.dns_server", S::Privacy, "Connections", "DNS server", "An https:// address for DNS over HTTPS, or a host name for DNS over TLS.", Text("", "https://dns.example/dns-query"), "doh"),
    s("privacy.popups", S::Privacy, "Site permissions", "Pop-up windows", "",
        Choice("block", &[("block", "Block"), ("allow", "Allow")]), "popups"),
    s("privacy.autoplay", S::Privacy, "Site permissions", "Autoplay", "",
        Choice("silent", &[("allow", "Allow"), ("silent", "Only without sound"), ("block", "Block")]), "video sound"),
    s("privacy.camera", S::Privacy, "Site permissions", "Camera", "", ASK, "webcam"),
    s("privacy.microphone", S::Privacy, "Site permissions", "Microphone", "", ASK, ""),
    s("privacy.location", S::Privacy, "Site permissions", "Location", "", ASK, "geolocation gps"),
    s("privacy.notifications", S::Privacy, "Site permissions", "Notifications", "", ASK, ""),
    s("privacy.history", S::Privacy, "Browsing data", "Remember history", "", Toggle(true), ""),
    s("privacy.clear_on_exit", S::Privacy, "Browsing data", "Clear when Solene closes", "", List(&[]), "cookies cache history delete"),

    s("passwords.save", S::Passwords, "Passwords", "Offer to save passwords", "Kept in your desktop's keyring, not in Solene's files.", Toggle(true), "login keyring wallet"),
    s("passwords.fill", S::Passwords, "Passwords", "Offer to fill passwords", "", Toggle(true), "autofill login"),

    s("downloads.ask", S::Downloads, "Saving", "Ask where to save each file", "", Toggle(false), "folder"),
    s("downloads.folder", S::Downloads, "Saving", "Folder", "", Text("", "Downloads"), "directory location"),
    s("downloads.panel", S::Downloads, "Saving", "Show the panel when a download starts", "", Toggle(true), ""),

    s("pages.zoom", S::Pages, "Display", "Standard zoom", "", Range { default: 100, min: 50, max: 200, step: 10, unit: "%" }, "size text"),
    s("pages.force_dark", S::Pages, "Display", "Darken light pages", "Only while Solene is dark. Turn it off per site in the site panel.", Toggle(false), "dark mode night"),
    s("pages.languages", S::Pages, "Display", "Languages", "Sites see this list, first choice first.", Text("", "en, nl"), "locale"),
    s("pages.autoscroll", S::Pages, "Scrolling", "Scroll by middle click", "", Toggle(true), "autoscroll wheel"),
    s("pages.link_preview", S::Pages, "Display", "Show where a link goes", "", Toggle(true), "status hover"),
    s("pages.reader_font", S::Pages, "Reader", "Reader font", "", Choice("serif", &[("serif", "Serif"), ("sans", "Sans")]), "reading article"),
    s("pages.reader_size", S::Pages, "Reader", "Reader text size", "", Range { default: 19, min: 14, max: 30, step: 1, unit: "px" }, "reading"),
    s("pages.reader_width", S::Pages, "Reader", "Reader width", "", Range { default: 680, min: 480, max: 960, step: 20, unit: "px" }, "reading"),

    s("network.proxy", S::Network, "Proxy", "Use a proxy", "",
        Choice("system", &[("system", "As this computer"), ("none", "No"), ("manual", "My own"), ("private", "Only in private windows")]), "vpn tor socks"),
    s("network.proxy_url", S::Network, "Proxy", "Proxy address", "http://, https://, socks5:// or socks5h://. With socks5h the proxy also looks up names.", Text("", "socks5h://127.0.0.1:9050"), "host port"),
    s("network.proxy_user", S::Network, "Proxy", "User name", "", Text("", "Optional"), ""),
    s("network.proxy_bypass", S::Network, "Proxy", "Not for", "Hosts that connect directly, such as *.example.org or 10.0.0.0/8.", List(&["localhost", "127.0.0.1"]), "exceptions"),
];

pub fn setting(key: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|setting| setting.key == key)
}

impl Setting {
    pub fn default(&self) -> Value {
        match self.kind {
            Toggle(value) => Value::Bool(value),
            Choice(value, _) | Text(value, _) => Value::text(value),
            Range { default, .. } => Value::Int(default),
            List(items) => Value::List(items.iter().map(|item| item.to_string()).collect()),
        }
    }

    /// Check a value from a file or a control. The message ends up in the
    /// config banner, so it says what is allowed.
    pub fn check(&self, value: &Value) -> Result<(), String> {
        match (self.kind, value) {
            (Toggle(_), Value::Bool(_))
            | (Text(..), Value::Text(_))
            | (List(_), Value::List(_)) => Ok(()),
            (Choice(_, options), Value::Text(text)) => {
                if options.iter().any(|(id, _)| id == text) {
                    return Ok(());
                }
                let expected: Vec<String> =
                    options.iter().map(|(id, _)| format!("`{id}`")).collect();
                Err(format!(
                    "invalid {} value `{text}`; expected one of: {}",
                    self.key,
                    expected.join(", ")
                ))
            }
            (Range { min, max, .. }, Value::Int(number)) => {
                if (min..=max).contains(number) {
                    Ok(())
                } else {
                    Err(format!(
                        "{} must be between {min} and {max}, got {number}",
                        self.key
                    ))
                }
            }
            _ => Err(format!(
                "invalid type for {}: expected {}, got {}",
                self.key,
                self.default().type_name(),
                value.type_name()
            )),
        }
    }

    /// Whether every word of a lower-case query appears in this setting.
    pub fn matches(&self, query: &str) -> bool {
        let hay = format!(
            "{} {} {} {} {}",
            self.label,
            self.help,
            self.group,
            self.section.label(),
            self.words
        )
        .to_lowercase();
        query.split_whitespace().all(|word| hay.contains(word))
    }
}

/// Settings that older code reads through typed `Config` fields.
fn typed(config: &Config, key: &str) -> Option<Value> {
    let c = config;
    Some(match key {
        "layout.tabs" => c.layout.tabs.as_str().into(),
        "layout.sidebar_side" => c.layout.sidebar_side.as_str().into(),
        "layout.sidebar_width" => Value::Int(i64::from(c.layout.sidebar_width)),
        "layout.collapsed" => c.layout.collapsed.into(),
        "layout.frameless" => c.layout.frameless.into(),
        "layout.page_card" => c.layout.page_card.into(),
        "toolbar.left" => Value::List(c.toolbar.left.clone()),
        "toolbar.right" => Value::List(c.toolbar.right.clone()),
        "toolbar.address_bar" => c.toolbar.address_bar.as_str().into(),
        "toolbar.address_shows" => c.toolbar.address_shows.as_str().into(),
        "appearance.mode" => c.appearance.mode.as_str().into(),
        "appearance.theme" => c.appearance.theme.as_str().into(),
        "appearance.density" => c.appearance.density.as_str().into(),
        "appearance.accent" => c.appearance.accent.as_str().into(),
        "search.default" => c.search.default.as_str().into(),
        "search.bangs" => c.search.bangs.into(),
        "search.suggestions" => c.search.suggestions.into(),
        _ => return None,
    })
}

fn set_typed(c: &mut Config, key: &str, value: &Value) -> bool {
    match (key, value) {
        ("layout.tabs", Value::Text(v)) => {
            c.layout.tabs = if v == "horizontal" {
                TabsLayout::Horizontal
            } else {
                TabsLayout::Vertical
            }
        }
        ("layout.sidebar_side", Value::Text(v)) => {
            c.layout.sidebar_side = if v == "right" {
                SidebarSide::Right
            } else {
                SidebarSide::Left
            }
        }
        ("layout.sidebar_width", Value::Int(v)) => c.layout.sidebar_width = *v as u16,
        ("layout.collapsed", Value::Bool(v)) => c.layout.collapsed = *v,
        ("layout.frameless", Value::Bool(v)) => c.layout.frameless = *v,
        ("layout.page_card", Value::Bool(v)) => c.layout.page_card = *v,
        ("toolbar.left", Value::List(v)) => c.toolbar.left = v.clone(),
        ("toolbar.right", Value::List(v)) => c.toolbar.right = v.clone(),
        ("toolbar.address_bar", Value::Text(v)) => {
            c.toolbar.address_bar = if v == "fill" {
                AddressBarLayout::Fill
            } else {
                AddressBarLayout::Centered
            }
        }
        ("toolbar.address_shows", Value::Text(v)) => {
            c.toolbar.address_shows = if v == "full" {
                AddressShows::Full
            } else {
                AddressShows::Host
            }
        }
        ("appearance.mode", Value::Text(v)) => {
            c.appearance.mode = match v.as_str() {
                "light" => AppearanceMode::Light,
                "dark" => AppearanceMode::Dark,
                _ => AppearanceMode::System,
            }
        }
        ("appearance.density", Value::Text(v)) => {
            c.appearance.density = match v.as_str() {
                "compact" => Density::Compact,
                "roomy" => Density::Roomy,
                _ => Density::Normal,
            }
        }
        ("appearance.theme", Value::Text(v)) => c.appearance.theme = v.clone(),
        ("appearance.accent", Value::Text(v)) => c.appearance.accent = v.clone(),
        ("search.default", Value::Text(v)) => c.search.default = v.clone(),
        ("search.bangs", Value::Bool(v)) => c.search.bangs = *v,
        ("search.suggestions", Value::Bool(v)) => c.search.suggestions = *v,
        _ => return false,
    }
    true
}

/// Whether older code already parses and writes this key.
pub(crate) fn is_typed(key: &str) -> bool {
    typed(&Config::default(), key).is_some()
}

impl Config {
    pub fn get(&self, key: &str) -> Value {
        if let Some(value) = typed(self, key).or_else(|| self.extra.get(key).cloned()) {
            return value;
        }
        match setting(key) {
            Some(setting) => setting.default(),
            None => {
                debug_assert!(false, "unknown setting {key}");
                Value::Bool(false)
            }
        }
    }

    /// Change one setting. Returns false when the value isn't allowed or
    /// nothing changed.
    pub fn set(&mut self, key: &str, value: impl Into<Value>) -> bool {
        let value = value.into();
        let Some(setting) = setting(key) else {
            return false;
        };
        if setting.check(&value).is_err() || self.get(key) == value {
            return false;
        }
        if set_typed(self, key, &value) {
            return true;
        }
        if value == setting.default() {
            self.extra.remove(key);
        } else {
            self.extra.insert(setting.key.to_string(), value);
        }
        true
    }

    pub fn reset(&mut self, key: &str) -> bool {
        setting(key).is_some_and(|setting| self.set(key, setting.default()))
    }

    pub fn is_default(&self, key: &str) -> bool {
        setting(key).is_some_and(|setting| self.get(key) == setting.default())
    }

    pub fn on(&self, key: &str) -> bool {
        matches!(self.get(key), Value::Bool(true))
    }

    pub fn int(&self, key: &str) -> i64 {
        match self.get(key) {
            Value::Int(value) => value,
            _ => 0,
        }
    }

    pub fn text(&self, key: &str) -> String {
        match self.get(key) {
            Value::Text(value) => value,
            _ => String::new(),
        }
    }

    pub fn list(&self, key: &str) -> Vec<String> {
        match self.get(key) {
            Value::List(value) => value,
            _ => Vec::new(),
        }
    }
}

pub type Extra = BTreeMap<String, Value>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse_config;
    use crate::update_config_text;
    use std::collections::BTreeSet;

    fn other_value(setting: &Setting) -> Value {
        match setting.kind {
            Toggle(value) => Value::Bool(!value),
            Choice(default, options) => {
                Value::text(options.iter().find(|(id, _)| *id != default).unwrap().0)
            }
            Range {
                default, max, step, ..
            } => Value::Int(if default + step <= max {
                default + step
            } else {
                default - step
            }),
            Text(..) => Value::text("x \"quoted\" # y"),
            List(_) => Value::List(vec!["a, b".into(), "c".into()]),
        }
    }

    #[test]
    fn every_setting_survives_a_round_trip_through_the_file() {
        let mut config = Config::default();
        for setting in SETTINGS {
            assert!(
                config.is_default(setting.key),
                "{} default differs",
                setting.key
            );
            assert!(
                config.set(setting.key, other_value(setting)),
                "{}",
                setting.key
            );
        }
        let text = update_config_text("# mine\n[layout]\nfuture = 1 # keep\n", &config);
        assert!(text.contains("# mine") && text.contains("future = 1 # keep"));
        let mut read = parse_config(&text).unwrap();
        for setting in SETTINGS {
            assert_eq!(
                read.get(setting.key),
                other_value(setting),
                "{}",
                setting.key
            );
            assert!(read.reset(setting.key));
        }
        let text = update_config_text(&text, &read);
        let read = parse_config(&text).unwrap();
        for setting in SETTINGS {
            assert!(
                read.is_default(setting.key),
                "{} was not reset",
                setting.key
            );
        }
    }

    #[test]
    fn defaults_are_valid_and_keys_unique() {
        let mut keys = BTreeSet::new();
        for setting in SETTINGS {
            assert!(keys.insert(setting.key), "duplicate {}", setting.key);
            assert_eq!(setting.key.split('.').count(), 2, "{}", setting.key);
            assert_eq!(setting.check(&setting.default()), Ok(()));
            assert!(!setting.label.is_empty());
        }
    }

    #[test]
    fn a_bad_value_reports_its_line_and_keeps_the_rest() {
        let source = "[tabs]\nsleep_after = 9000\nsleep = false\n";
        let (config, error) = crate::config::parse_config_lenient(source, &Config::default());
        let error = error.expect("error");
        assert_eq!(error.line, Some(2));
        assert!(
            error.message.contains("between 5 and 720"),
            "{}",
            error.message
        );
        assert_eq!(config.int("tabs.sleep_after"), 60);
        assert!(!config.on("tabs.sleep"));
    }

    #[test]
    fn search_finds_words_people_use() {
        let hit = |query: &str, key: &str| {
            assert!(setting(key).unwrap().matches(query), "{query} misses {key}");
        };
        hit("hibernate", "tabs.sleep");
        hit("dark mode", "appearance.mode");
        hit("adblock", "privacy.adblock");
        hit("vpn", "network.proxy");
    }
}
