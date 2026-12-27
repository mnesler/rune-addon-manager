//! Downloading a zip and swapping it into the AddOns folder. Port of the second half of
//! `src/main/github.ts`: `.toc` discovery inside archives, `.pkgmeta`, staged installs.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::github::{Latest, Result, UA, Via, agent};

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

fn toc_base(file: &str) -> String {
    static SUFFIX: OnceLock<Regex> = OnceLock::new();
    let stem = file.get(..file.len().saturating_sub(4)).unwrap_or(file);
    re(&SUFFIX, r"(?i)[-_](mainline|vanilla|classic|cata|wrath|wotlk|tbc|bcc|mists|mop|era)$").replace(stem, "").into_owned()
}

fn is_toc(name: &str) -> bool {
    name.to_lowercase().ends_with(".toc")
}

fn dir_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Find addon folders inside an extracted archive. Returns `(source path, addon name)`.
pub fn find_addon_dirs(dir: &Path, depth: usize) -> Vec<(PathBuf, String)> {
    let Ok(rd) = fs::read_dir(dir) else { return vec![] };
    let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    let tocs: Vec<String> = entries
        .iter()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_toc(n))
        .collect();
    if !tocs.is_empty() {
        let own = dir_name(dir).to_lowercase();
        let matched = tocs.iter().any(|t| toc_base(t).to_lowercase() == own);
        // Name matches the folder: a normal addon. Otherwise (e.g. a GitHub zipball root such as
        // "owner-repo-sha") the repo itself is the addon, named after its .toc.
        let name = if matched { dir_name(dir) } else { toc_base(&tocs[0]) };
        return vec![(dir.to_path_buf(), name)];
    }
    if depth >= 4 {
        return vec![];
    }
    let mut found = vec![];
    for e in entries {
        let n = e.file_name().to_string_lossy().into_owned();
        if e.path().is_dir() && n != "__MACOSX" && !n.starts_with('.') {
            found.extend(find_addon_dirs(&e.path(), depth + 1));
        }
    }
    found
}

/// Interface numbers a folder's .toc files declare (e.g. 120100). Empty if none are declared.
fn toc_interfaces(dir: &Path) -> Vec<u64> {
    static IFACE: OnceLock<Regex> = OnceLock::new();
    static MAINLINE: OnceLock<Regex> = OnceLock::new();
    let mut nums = vec![];
    let Ok(rd) = fs::read_dir(dir) else { return nums };
    for e in rd.filter_map(|e| e.ok()) {
        let f = e.file_name().to_string_lossy().into_owned();
        if !is_toc(&f) {
            continue;
        }
        if re(&MAINLINE, r"(?i)[-_]mainline\.toc$").is_match(&f) {
            nums.push(120000); // a dedicated mainline toc
        }
        let text = fs::read(e.path()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        if let Some(m) = re(&IFACE, r"(?im)^##\s*Interface\s*:\s*(.+)$").captures(&text) {
            nums.extend(m[1].split(|c: char| c == ',' || c.is_whitespace()).filter_map(|n| n.parse::<u64>().ok()));
        }
    }
    nums
}

/// Forever runs the current (mainline-numbered, 10xxxx+) client. Classic builds use 1xxxx-5xxxx.
fn supports_forever(nums: &[u64]) -> bool {
    nums.is_empty() || nums.iter().any(|&n| n >= 100_000)
}

#[derive(Default, Debug)]
pub struct PkgMeta {
    pub package_as: Option<String>,
    /// `(path inside the package, new top-level folder)`
    pub moves: Vec<(String, String)>,
    pub has_externals: bool,
}

/// Minimal reader for the packager `.pkgmeta` fields that matter for a source install.
pub fn parse_pkgmeta(text: &str) -> PkgMeta {
    static KEY: OnceLock<Regex> = OnceLock::new();
    static MOVE: OnceLock<Regex> = OnceLock::new();
    let mut out = PkgMeta::default();
    let mut section = String::new();
    for raw in text.lines() {
        let t = raw.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if !raw.starts_with(char::is_whitespace) {
            let m = re(&KEY, r"^([A-Za-z-]+):\s*(.*)$").captures(raw);
            section = m.as_ref().map(|m| m[1].to_owned()).unwrap_or_default();
            if let Some(m) = m {
                match section.as_str() {
                    "package-as" => out.package_as = Some(m[2].trim().to_owned()),
                    "externals" => out.has_externals = true,
                    _ => {}
                }
            }
        } else if section == "move-folders"
            && let Some(m) = re(&MOVE, r"^(.+?):\s*(.+)$").captures(t) {
                out.moves.push((m[1].replace('\\', "/"), m[2].trim().to_owned()));
            }
    }
    out
}

/// The download is a build for another client (Classic, Era...).
#[derive(Debug)]
pub enum InstallError {
    WrongClient(String),
    Other(String),
}

impl InstallError {
    pub fn message(&self) -> &str {
        match self {
            InstallError::WrongClient(m) | InstallError::Other(m) => m,
        }
    }
}

impl From<String> for InstallError {
    fn from(s: String) -> Self {
        InstallError::Other(s)
    }
}

#[derive(Debug, Default)]
pub struct InstallResult {
    pub folders: Vec<String>,
    pub notes: Vec<String>,
}

struct Job {
    src: PathBuf,
    name: String,
    /// Paths inside `src` that were moved out to their own folder.
    exclude: Vec<PathBuf>,
}

/// Deletes the extraction folder however the install ends.
struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn download(url: &str, token: &str) -> Result<Vec<u8>> {
    let host_is_api = url.starts_with("https://api.github.com/");
    let mut req = agent().get(url).header("User-Agent", UA).header("Accept", "*/*"); // octet-stream makes GitHub's source-zip endpoint answer 415
    if !token.is_empty() && host_is_api {
        req = req.header("Authorization", format!("Bearer {token}"));
    }
    let mut res = req.call().map_err(|e| format!("Download failed: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("Download failed ({}).", res.status().as_u16()));
    }
    res.body_mut()
        .with_config()
        .limit(512 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("Download failed: {e}"))
}

fn copy_dir(src: &Path, dst: &Path, exclude: &[PathBuf]) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let p = e.path();
        if exclude.contains(&p) {
            continue;
        }
        let to = dst.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &to, exclude)?;
        } else {
            fs::copy(&p, &to)?;
        }
    }
    Ok(())
}

pub fn install_from(latest: &Latest, addons_path: &Path, token: &str) -> std::result::Result<InstallResult, InstallError> {
    let buf = download(&latest.url, token)?;
    install_archive(buf, latest, addons_path)
}

/// Unpack a downloaded zip and swap its addon folders into `addons_path`.
pub fn install_archive(buf: Vec<u8>, latest: &Latest, addons_path: &Path) -> std::result::Result<InstallResult, InstallError> {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = TempDir(std::env::temp_dir().join(format!("wam-{}-{nanos}", std::process::id())));
    fs::create_dir_all(&tmp.0).map_err(|e| format!("Could not create a temp folder: {e}"))?;
    zip::ZipArchive::new(Cursor::new(buf))
        .and_then(|mut z| z.extract(&tmp.0))
        .map_err(|e| format!("The download is not a valid zip: {e}"))?;

    let found = find_addon_dirs(&tmp.0, 0);
    if found.is_empty() {
        return Err("No addon (.toc) found inside the download.".to_string().into());
    }
    if latest.verify && !found.iter().any(|(src, _)| supports_forever(&toc_interfaces(src))) {
        return Err(InstallError::WrongClient(format!(
            "{} is built for another client (its .toc has no retail-era Interface).",
            latest.asset_name
        )));
    }

    // A source download is not packaged. `.pkgmeta` says what the packager would have done:
    // name the folder and move bundled plugins out to the top level.
    let mut notes: Vec<String> = vec![];
    let mut jobs: Vec<Job> = vec![];
    for (src, name) in found {
        let meta_file = src.join(".pkgmeta");
        let Ok(text) = fs::read(&meta_file) else {
            jobs.push(Job { src, name, exclude: vec![] });
            continue;
        };
        let pm = parse_pkgmeta(&String::from_utf8_lossy(&text));
        let main = pm.package_as.clone().filter(|s| !s.is_empty()).unwrap_or(name);
        let mut exclude = vec![];
        let mut plugins = vec![];
        for (from, to) in &pm.moves {
            let parts: Vec<&str> = from.split('/').collect();
            let rel = if parts[0].eq_ignore_ascii_case(&main) { &parts[1..] } else { &parts[..] };
            let inner = rel.iter().fold(src.clone(), |p, s| p.join(s));
            // Never follow `..` out of the package.
            if rel.iter().all(|s| *s != ".." && *s != ".") && inner.starts_with(&src) && inner.exists() {
                plugins.push(Job { src: inner.clone(), name: to.clone(), exclude: vec![] });
                exclude.push(inner);
            }
        }
        jobs.push(Job { src, name: main, exclude });
        jobs.extend(plugins); // main addon first
        if pm.has_externals && latest.via != Via::Release {
            notes.push("This repo pulls some libraries in at build time, so a source install may be missing them.".into());
        }
    }

    fs::create_dir_all(addons_path).map_err(|e| format!("Could not create the AddOns folder: {e}"))?;
    let mut names: Vec<String> = vec![];
    for job in jobs {
        if names.iter().any(|n| n.eq_ignore_ascii_case(&job.name)) || !safe_folder_name(&job.name) {
            continue;
        }
        let dest = addons_path.join(&job.name);
        let staging = addons_path.join(format!("{}.wam-new", job.name));
        let _ = fs::remove_dir_all(&staging);
        let swap = || -> std::io::Result<()> {
            copy_dir(&job.src, &staging, &job.exclude)?;
            let _ = fs::remove_dir_all(&dest);
            fs::rename(&staging, &dest)
        };
        if let Err(e) = swap() {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("Could not write {}: {e}. Is the game running?", job.name).into());
        }
        names.push(job.name);
    }
    notes.dedup();
    Ok(InstallResult { folders: names, notes })
}

fn safe_folder_name(f: &str) -> bool {
    !f.is_empty() && !f.contains('/') && !f.contains('\\') && f != ".." && f != "."
}

pub fn remove_folders(addons_path: &Path, folders: &[String]) {
    for f in folders {
        // Folder names come from our own scan/DB, but never allow path traversal.
        if !safe_folder_name(f) {
            continue;
        }
        let p = addons_path.join(f);
        if p.exists() {
            let _ = fs::remove_dir_all(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkgmeta_reads_package_as_and_moves() {
        let pm = parse_pkgmeta("package-as: Details\n\nmove-folders:\n  Details/plugins/Streamer: Details_Streamer\n  Details/plugins/RaidCheck: Details_RaidCheck\nexternals:\n  libs/x: url\n");
        assert_eq!(pm.package_as.as_deref(), Some("Details"));
        assert_eq!(pm.moves.len(), 2);
        assert_eq!(pm.moves[0], ("Details/plugins/Streamer".into(), "Details_Streamer".into()));
        assert!(pm.has_externals);
    }

    #[test]
    fn toc_names_lose_client_suffixes() {
        assert_eq!(toc_base("Foo-Mainline.toc"), "Foo");
        assert_eq!(toc_base("Foo.toc"), "Foo");
        assert_eq!(toc_base("Foo_Vanilla.toc"), "Foo");
    }

    #[test]
    fn forever_needs_a_modern_interface() {
        assert!(supports_forever(&[]));
        assert!(supports_forever(&[11500, 120100]));
        assert!(!supports_forever(&[11500, 20504]));
    }

    #[test]
    fn folder_names_cannot_escape() {
        assert!(!safe_folder_name("../x") && !safe_folder_name("..") && safe_folder_name("DBM-Core"));
    }
}

#[cfg(test)]
mod archive_tests {
    use std::io::Write;

    use super::*;

    /// A zip of `(path, contents)` entries.
    fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (path, body) in files {
            w.start_file(*path, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn latest(via: Via, verify: bool) -> Latest {
        Latest { tag: "v2".into(), published: None, url: String::new(), asset_name: "x.zip".into(), via, verify }
    }

    fn temp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("wam-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn a_release_zip_replaces_the_old_folder_whole() {
        let addons = temp("release");
        fs::create_dir_all(addons.join("Foo")).unwrap();
        fs::write(addons.join("Foo").join("old.lua"), "old").unwrap();
        let zip = zip_of(&[("Foo/Foo.toc", "## Title: Foo\n## Interface: 120100\n"), ("Foo/new.lua", "new")]);
        let r = install_archive(zip, &latest(Via::Release, false), &addons).unwrap();
        assert_eq!(r.folders, ["Foo"]);
        assert!(addons.join("Foo/new.lua").exists());
        assert!(!addons.join("Foo/old.lua").exists(), "the old version is swapped out whole");
        assert!(!addons.join("Foo.wam-new").exists(), "no staging folder is left behind");
        let _ = fs::remove_dir_all(addons);
    }

    #[test]
    fn a_source_zip_is_named_by_its_toc_and_pkgmeta_moves_plugins_out() {
        let addons = temp("source");
        let zip = zip_of(&[
            ("owner-repo-abc123/.pkgmeta", "package-as: Details\nmove-folders:\n  Details/plugins/Streamer: Details_Streamer\n"),
            ("owner-repo-abc123/Details.toc", "## Title: Details\n"),
            ("owner-repo-abc123/core.lua", "x"),
            ("owner-repo-abc123/plugins/Streamer/Details_Streamer.toc", "## Title: Streamer\n"),
            ("owner-repo-abc123/plugins/Streamer/s.lua", "x"),
        ]);
        let r = install_archive(zip, &latest(Via::Code, false), &addons).unwrap();
        assert_eq!(r.folders, ["Details", "Details_Streamer"]);
        assert!(addons.join("Details/core.lua").exists());
        assert!(addons.join("Details_Streamer/s.lua").exists());
        assert!(!addons.join("Details/plugins/Streamer").exists(), "moved plugins are not duplicated inside the main addon");
        let _ = fs::remove_dir_all(addons);
    }

    #[test]
    fn a_classic_only_zip_is_refused_and_touches_nothing() {
        let addons = temp("classic");
        let zip = zip_of(&[("Foo/Foo.toc", "## Interface: 11500\n"), ("Foo/a.lua", "x")]);
        let err = install_archive(zip, &latest(Via::Release, true), &addons).unwrap_err();
        assert!(matches!(err, InstallError::WrongClient(_)));
        assert!(!addons.join("Foo").exists());
        let _ = fs::remove_dir_all(addons);
    }

    #[test]
    fn junk_is_rejected_without_a_panic() {
        let addons = temp("junk");
        assert!(install_archive(b"not a zip".to_vec(), &latest(Via::Release, false), &addons).is_err());
        let empty = zip_of(&[("readme.txt", "hi")]);
        assert!(install_archive(empty, &latest(Via::Release, false), &addons).is_err(), "no .toc means no addon");
        let _ = fs::remove_dir_all(addons);
    }

    #[test]
    fn remove_folders_will_not_leave_the_addons_folder() {
        let root = temp("remove");
        let addons = root.join("AddOns");
        fs::create_dir_all(addons.join("Foo")).unwrap();
        fs::create_dir_all(root.join("Precious")).unwrap();
        remove_folders(&addons, &["Foo".into(), "..".into(), "../Precious".into(), r"..\Precious".into()]);
        assert!(!addons.join("Foo").exists());
        assert!(root.join("Precious").exists());
        let _ = fs::remove_dir_all(root);
    }
}
