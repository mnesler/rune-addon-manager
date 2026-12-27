//! Plain data shared by the backend and the UI. Mirrors `src/shared/types.ts` of the Electron app.

/// This app manages one game client only: WoW Forever.
pub const FLAVOR: &str = "_forever_";
pub const FLAVOR_LABEL: &str = "Forever";

/// Where an addon's updates come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Source {
    /// The latest release, unless a tag is more than ~3 months newer.
    #[default]
    Auto,
    Releases,
    Tags,
    Code,
}

impl Source {
    pub const ALL: [Source; 4] = [Source::Auto, Source::Releases, Source::Tags, Source::Code];

    /// The value stored in the database (the same strings the Electron app wrote).
    pub fn id(self) -> &'static str {
        match self {
            Source::Auto => "auto",
            Source::Releases => "releases",
            Source::Tags => "tags",
            Source::Code => "code",
        }
    }

    pub fn from_id(s: &str) -> Source {
        Source::ALL.into_iter().find(|x| x.id() == s).unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            Source::Auto => "Auto",
            Source::Releases => "Releases",
            Source::Tags => "Tags",
            Source::Code => "Latest code",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Unlinked,
    Current,
    Update,
    Unchecked,
    Missing,
    Error,
}

/// One addon as shown in the UI: a discovered folder (plus its modules) merged with its GitHub link.
#[derive(Clone, Debug)]
pub struct AddonView {
    pub key: String,
    /// Primary folder name.
    pub folder: String,
    /// Primary + module folders.
    pub folders: Vec<String>,
    pub name: String,
    pub author: String,
    /// From the .toc.
    pub version: String,
    pub notes: String,
    /// `Interface\Icons\<name>` from the .toc, if any.
    pub wow_icon: Option<String>,
    /// owner/repo found in the .toc metadata.
    pub github_hint: Option<String>,
    pub link_id: Option<i64>,
    pub source: Source,
    pub repo: Option<String>,
    pub installed_tag: Option<String>,
    pub latest_tag: Option<String>,
    pub latest_published: Option<String>,
    pub last_checked: Option<i64>,
    pub status: Status,
    pub error: Option<String>,
}

impl AddonView {
    /// The version the user has: the tag we installed, else what the .toc says.
    pub fn installed(&self) -> &str {
        self.installed_tag.as_deref().unwrap_or(&self.version)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub wow_root: String,
    pub auto_update: bool,
    pub check_interval_min: u32,
    pub github_token: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            wow_root: r"C:\Program Files (x86)\World of Warcraft".into(),
            auto_update: false,
            check_interval_min: 60,
            github_token: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ActionResult {
    pub ok: bool,
    pub message: String,
}

impl ActionResult {
    pub fn ok(message: impl Into<String>) -> Self {
        ActionResult { ok: true, message: message.into() }
    }
    pub fn err(message: impl Into<String>) -> Self {
        ActionResult { ok: false, message: message.into() }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScanResult {
    pub root: String,
    pub root_exists: bool,
    /// The `_forever_` client folder is present.
    pub forever_found: bool,
}
