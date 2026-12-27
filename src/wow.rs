//! Finding installed addons: `.toc` parsing and module grouping. Port of `src/main/wow.ts`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::model::{FLAVOR, ScanResult};

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

pub fn addons_dir(root: &str) -> PathBuf {
    Path::new(root).join(FLAVOR).join("Interface").join("AddOns")
}

/// Only the Forever client folder is managed; other clients in the install are ignored.
pub fn scan_root(root: &str) -> ScanResult {
    let p = Path::new(root);
    if !p.exists() {
        return ScanResult { root: root.into(), root_exists: false, forever_found: false };
    }
    ScanResult { root: root.into(), root_exists: true, forever_found: p.join(FLAVOR).is_dir() }
}

// ---------- .toc parsing ----------

/// Strip WoW colour codes, textures and newlines from a title or note.
pub fn clean_text(s: &str) -> String {
    static C: OnceLock<Regex> = OnceLock::new();
    static T: OnceLock<Regex> = OnceLock::new();
    let s = re(&C, r"\|c[0-9a-fA-F]{8}").replace_all(s, "");
    let s = s.replace("|r", "");
    let s = re(&T, r"\|T.*?\|t").replace_all(&s, "");
    s.replace("|n", " ").trim().to_owned()
}

/// `## Key: value` lines, keys lowercased.
pub fn parse_toc(text: &str) -> HashMap<String, String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(&R, r"^##\s*([^:]+?)\s*:\s*(.*?)\s*$");
    let mut out = HashMap::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        if let Some(m) = r.captures(line) {
            out.insert(m[1].to_lowercase(), m[2].to_owned());
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Discovered {
    pub folder: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub notes: String,
    pub wow_icon: Option<String>,
    pub github_hint: Option<String>,
    pub deps: Vec<String>,
}

pub fn github_from_text(text: &str) -> Option<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let m = re(&R, r"(?i)github\.com/([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+)").captures(text)?;
    let repo = m[2].strip_suffix(".git").unwrap_or(&m[2]);
    Some(format!("{}/{}", &m[1], repo))
}

fn read_toc(dir: &Path, folder: &str) -> Option<HashMap<String, String>> {
    let mut files: Vec<String> = fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| f.to_lowercase().ends_with(".toc"))
        .collect();
    files.sort();
    // Prefer the plain <Folder>.toc, else any (flavour-specific tocs share metadata).
    let exact = format!("{}.toc", folder.to_lowercase());
    let file = files.iter().find(|f| f.to_lowercase() == exact).or_else(|| files.first())?;
    let bytes = fs::read(dir.join(file)).ok()?;
    Some(parse_toc(&String::from_utf8_lossy(&bytes)))
}

pub fn discover_folders(root: &str) -> Vec<Discovered> {
    static ICON: OnceLock<Regex> = OnceLock::new();
    let base = addons_dir(root);
    let Ok(rd) = fs::read_dir(&base) else { return vec![] };
    let mut dirs: Vec<_> = rd.filter_map(|e| e.ok()).filter(|e| e.path().is_dir()).collect();
    dirs.sort_by_key(|e| e.file_name());
    let mut out = Vec::new();
    for d in dirs {
        let name = d.file_name().to_string_lossy().into_owned();
        if name.starts_with("Blizzard_") || name.ends_with(".wam-new") {
            continue;
        }
        let Some(toc) = read_toc(&d.path(), &name) else { continue };
        let get = |k: &str| toc.get(k).map(String::as_str).unwrap_or("");
        let title = clean_text(get("title"));
        let icon_raw = [get("icontexture"), get("iconatlas")].into_iter().find(|s| !s.is_empty()).unwrap_or("");
        let icon = re(&ICON, r"(?i)Interface[\\/]+Icons[\\/]+([A-Za-z0-9_]+)")
            .captures(icon_raw)
            .map(|m| m[1].to_lowercase());
        let mut meta: Vec<(&String, &String)> =
            toc.iter().filter(|(k, _)| k.starts_with("x-") || *k == "notes" || *k == "website").collect();
        meta.sort();
        let meta = meta.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>().join(" ");
        let deps = [get("dependencies"), get("requireddeps")]
            .iter()
            .filter(|s| !s.is_empty())
            .flat_map(|s| s.split(|c: char| c == ',' || c.is_whitespace()))
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        out.push(Discovered {
            folder: name.clone(),
            name: if title.is_empty() { name } else { title },
            author: clean_text(get("author")),
            version: clean_text(get("version")),
            notes: clean_text(get("notes")),
            wow_icon: icon,
            github_hint: github_from_text(&meta),
            deps,
        });
    }
    out
}

/// Is `child` a module/plugin of `parent` (e.g. DBM-GUI of DBM-Core)?
pub fn is_module_of(child: &Discovered, parent: &Discovered) -> bool {
    if child.folder == parent.folder {
        return false;
    }
    let (c, p) = (child.folder.to_lowercase(), parent.folder.to_lowercase());
    if c.starts_with(&format!("{p}_")) || c.starts_with(&format!("{p}-")) {
        return true;
    }
    if !child.deps.iter().any(|d| d.to_lowercase() == p) {
        return false;
    }
    let token = |s: &str| s.split(['-', '_', ' ']).next().unwrap_or("").to_owned();
    c.starts_with(&p) || token(&c) == token(&p)
}

#[derive(Clone, Debug)]
pub struct Group {
    pub main: Discovered,
    pub modules: Vec<Discovered>,
}

impl Group {
    pub fn folders(&self) -> Vec<String> {
        std::iter::once(self.main.folder.clone()).chain(self.modules.iter().map(|m| m.folder.clone())).collect()
    }
}

/// Collapse module folders under their parent so the UI shows one row per addon.
pub fn group_discovered(all: &[Discovered]) -> Vec<Group> {
    let mut parent_of: HashMap<&str, &Discovered> = HashMap::new();
    for c in all {
        // The shortest-named parent, so DBM-GUI groups under DBM-Core, not a sibling.
        let mut parents: Vec<&Discovered> = all.iter().filter(|p| is_module_of(c, p)).collect();
        parents.sort_by_key(|p| p.folder.len());
        if let Some(p) = parents.first() {
            parent_of.insert(&c.folder, p);
        }
    }
    let root_of = |d: &'_ Discovered| -> String {
        let mut cur = d;
        let mut seen = HashSet::new();
        while let Some(p) = parent_of.get(cur.folder.as_str()) {
            if !seen.insert(cur.folder.as_str()) {
                break;
            }
            cur = p;
        }
        cur.folder.clone()
    };
    let by_folder: HashMap<&str, &Discovered> = all.iter().map(|d| (d.folder.as_str(), d)).collect();
    let mut groups: Vec<Group> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for d in all {
        let root = root_of(d);
        let i = *index.entry(root.clone()).or_insert_with(|| {
            groups.push(Group { main: by_folder[root.as_str()].clone(), modules: vec![] });
            groups.len() - 1
        });
        if root != d.folder {
            groups[i].modules.push(d.clone());
        }
    }
    groups.sort_by_key(|g| g.main.name.to_lowercase());
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toc_fields_and_colour_codes() {
        let t = parse_toc("\u{feff}## Title: |cffff0000Hello|r World\n## Author : me\r\n## X-Website: https://github.com/a/b.git\n");
        assert_eq!(clean_text(&t["title"]), "Hello World");
        assert_eq!(t["author"], "me");
        assert_eq!(github_from_text(&t["x-website"]).as_deref(), Some("a/b"));
    }

    fn d(folder: &str, deps: &[&str]) -> Discovered {
        Discovered {
            folder: folder.into(),
            name: folder.into(),
            author: String::new(),
            version: String::new(),
            notes: String::new(),
            wow_icon: None,
            github_hint: None,
            deps: deps.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn modules_group_under_their_parent() {
        let all = vec![d("DBM-Core", &[]), d("DBM-GUI", &["DBM-Core"]), d("Details", &[]), d("DBM-GUI-Skin", &[])];
        let g = group_discovered(&all);
        let names: Vec<_> = g.iter().map(|g| g.main.folder.as_str()).collect();
        assert_eq!(names, ["DBM-Core", "Details"]);
        assert_eq!(g[0].modules.len(), 2);
    }
}
