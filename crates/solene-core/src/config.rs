use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabsLayout {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressBarLayout {
    Centered,
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressShows {
    Host,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceMode {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Density {
    Compact,
    Normal,
    Roomy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutConfig {
    pub tabs: TabsLayout,
    pub sidebar_side: SidebarSide,
    pub sidebar_width: u16,
    pub collapsed: bool,
    pub frameless: bool,
    pub page_card: bool,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            tabs: TabsLayout::Vertical,
            sidebar_side: SidebarSide::Left,
            sidebar_width: 200,
            collapsed: false,
            frameless: false,
            page_card: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolbarConfig {
    pub left: Vec<String>,
    pub right: Vec<String>,
    pub address_bar: AddressBarLayout,
    pub address_shows: AddressShows,
}

impl Default for ToolbarConfig {
    fn default() -> Self {
        Self {
            left: vec![
                "sidebar".to_string(),
                "back".to_string(),
                "forward".to_string(),
                "reload".to_string(),
            ],
            right: vec![
                "extensions".to_string(),
                "profile".to_string(),
                "menu".to_string(),
            ],
            address_bar: AddressBarLayout::Centered,
            address_shows: AddressShows::Host,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceConfig {
    pub mode: AppearanceMode,
    pub theme: String,
    pub density: Density,
    pub accent: String,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            mode: AppearanceMode::System,
            theme: "neutral".to_string(),
            density: Density::Normal,
            accent: "sunset".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchConfig {
    pub default: String,
    pub bangs: bool,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            default: "duckduckgo".to_string(),
            bangs: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub layout: LayoutConfig,
    pub toolbar: ToolbarConfig,
    pub appearance: AppearanceConfig,
    pub search: SearchConfig,
    pub keys: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        let mut keys = BTreeMap::new();
        keys.insert("ctrl+t".to_string(), "tab.new".to_string());
        keys.insert("ctrl+l".to_string(), "address.focus".to_string());
        keys.insert("ctrl+s".to_string(), "sidebar.toggle".to_string());
        Self {
            layout: LayoutConfig::default(),
            toolbar: ToolbarConfig::default(),
            appearance: AppearanceConfig::default(),
            search: SearchConfig::default(),
            keys,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub line: Option<usize>,
    pub message: String,
}

impl ConfigError {
    pub fn new(line: Option<usize>, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {}: {}", line, self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadResult {
    Unchanged,
    Reloaded,
    Failed(ConfigError),
}

pub fn default_config_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
        PathBuf::from(dir).join("solene").join("solene.toml")
    } else if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
        PathBuf::from(home)
            .join(".config")
            .join("solene")
            .join("solene.toml")
    } else {
        PathBuf::from("solene.toml")
    }
}

#[derive(Debug, Clone)]
pub struct ConfigStore {
    path: PathBuf,
    config: Config,
    last_error: Option<ConfigError>,
    last_modified: Option<SystemTime>,
    last_contents: Option<String>,
}

impl ConfigStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let mut store = Self {
            path,
            config: Config::default(),
            last_error: None,
            last_modified: None,
            last_contents: None,
        };
        let _ = store.reload();
        store
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn last_error(&self) -> Option<&ConfigError> {
        self.last_error.as_ref()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn reload(&mut self) -> ReloadResult {
        // Implemented by the phase 1 config builder; keep the last good config on failure.
        let result = match std::fs::read_to_string(&self.path) {
            Ok(contents) => {
                if self.last_contents.as_deref() == Some(contents.as_str()) {
                    return ReloadResult::Unchanged;
                }
                self.last_contents = Some(contents);
                self.last_error = Some(ConfigError::new(
                    None,
                    "config parsing is not implemented yet",
                ));
                ReloadResult::Failed(self.last_error.clone().expect("just set"))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if self.last_contents.is_none() {
                    self.last_contents = Some(String::new());
                }
                ReloadResult::Unchanged
            }
            Err(error) => {
                let error = ConfigError::new(None, format!("cannot read config: {error}"));
                self.last_error = Some(error.clone());
                ReloadResult::Failed(error)
            }
        };
        if let Ok(metadata) = std::fs::metadata(&self.path) {
            self.last_modified = metadata.modified().ok();
        }
        result
    }

    pub fn reload_if_changed(&mut self) -> ReloadResult {
        let metadata = match std::fs::metadata(&self.path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return ReloadResult::Unchanged;
            }
            Err(error) => {
                let error = ConfigError::new(None, format!("cannot stat config: {error}"));
                self.last_error = Some(error.clone());
                return ReloadResult::Failed(error);
            }
        };
        if let (Some(previous), Ok(modified)) = (self.last_modified, metadata.modified())
            && previous == modified
        {
            return ReloadResult::Unchanged;
        }
        self.reload()
    }
}
