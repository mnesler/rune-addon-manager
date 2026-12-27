//! GitHub lookups: latest release, tag or commit, and choosing which download to use.
//! Port of the first half of `src/main/github.ts`; installing lives in `install.rs`.

use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use serde_json::Value;
use ureq::Agent;

use crate::model::Source;

pub const UA: &str = "wow-addon-manager";

pub fn agent() -> &'static Agent {
    static A: OnceLock<Agent> = OnceLock::new();
    A.get_or_init(|| {
        Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(120)))
            .build()
            .into()
    })
}

pub type Result<T> = std::result::Result<T, String>;

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

/// `owner/repo` from `owner/repo` or any GitHub URL (including `/tree/<tag>` links).
pub fn parse_repo(input: &str) -> Result<String> {
    static URL: OnceLock<Regex> = OnceLock::new();
    static BARE: OnceLock<Regex> = OnceLock::new();
    let s = input.trim();
    let s = s.strip_suffix(".git").unwrap_or(s);
    let m = re(&URL, r"(?i)github\.com[/:]([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+)")
        .captures(s)
        .or_else(|| re(&BARE, r"^([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+)$").captures(s));
    let Some(m) = m else {
        return Err("That does not look like a GitHub repository (use owner/repo or a URL).".into());
    };
    let name = m[2].strip_suffix(".git").unwrap_or(&m[2]);
    Ok(format!("{}/{}", &m[1], name))
}

/// GET a GitHub API path. `Ok(None)` is a 404.
fn gh(path: &str, token: &str) -> Result<Option<Value>> {
    let mut req = agent()
        .get(format!("https://api.github.com{path}"))
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", UA);
    if !token.is_empty() {
        req = req.header("Authorization", format!("Bearer {token}"));
    }
    let mut res = req.call().map_err(|e| format!("Network error: {e}"))?;
    let status = res.status().as_u16();
    match status {
        404 => Ok(None),
        403 | 429 => {
            if res.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()) == Some("0") {
                Err("GitHub rate limit reached. Add a token in Settings or try again later.".into())
            } else {
                Err(format!("GitHub refused the request ({status})."))
            }
        }
        s if !(200..300).contains(&s) => Err(format!("GitHub error {s}.")),
        _ => res.body_mut().read_json::<Value>().map(Some).map_err(|e| format!("Bad answer from GitHub: {e}")),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Via {
    Release,
    Tag,
    Code,
}

#[derive(Clone, Debug)]
pub struct Latest {
    pub tag: String,
    pub published: Option<String>,
    pub url: String,
    pub asset_name: String,
    pub via: Via,
    /// The file name suggests another client; check the .toc inside before installing.
    pub verify: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
}

/// Release zips are often named per client. Skip builds made for other clients (Classic, Era,
/// Cataclysm, ...) and prefer plain/mainline builds, which is what Forever uses.
pub fn pick_asset(assets: &[Asset]) -> Option<(Asset, bool)> {
    static OTHER: OnceLock<Regex> = OnceLock::new();
    static MAIN: OnceLock<Regex> = OnceLock::new();
    static JUNK: OnceLock<Regex> = OnceLock::new();
    let other = re(
        &OTHER,
        r"(?i)classic|vanilla|(^|[^a-z])era([^a-z]|$)|cata|wrath|wotlk|tbc|bcc|(^|[^a-z])mop([^a-z]|$)|pandaria",
    );
    let mainline = re(&MAIN, r"(?i)(^|[^a-z])(retail|mainline|main)([^a-z]|$)");
    let junk = re(&JUNK, r"(?i)nolib|debug|source|src");
    let score = |name: &str| -> i32 {
        if other.is_match(name) {
            return -10;
        }
        let mut s = if mainline.is_match(name) { 10 } else { 0 };
        if junk.is_match(name) {
            s -= 1;
        }
        s
    };
    let mut ranked: Vec<(i32, &Asset)> =
        assets.iter().filter(|a| a.name.to_lowercase().ends_with(".zip")).map(|a| (score(&a.name), a)).collect();
    // Stable sort, best first, so ties keep the release's own order.
    ranked.sort_by_key(|x| std::cmp::Reverse(x.0));
    // Packagers often mislabel multi-client zips (e.g. "-bcc" on a package whose .toc also lists
    // retail). A name that looks like another client is only a hint: the installer checks the .toc.
    ranked.first().map(|(s, a)| ((*a).clone(), *s >= 0))
}

fn from_release(repo: &str, token: &str) -> Result<Option<Latest>> {
    let Some(rel) = gh(&format!("/repos/{repo}/releases/latest"), token)? else { return Ok(None) };
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_owned();
    let assets: Vec<Asset> = rel["assets"]
        .as_array()
        .map(|a| a.iter().map(|x| Asset { name: s(x, "name"), url: s(x, "browser_download_url") }).collect())
        .unwrap_or_default();
    let tag = s(&rel, "tag_name");
    let published = rel["published_at"].as_str().map(str::to_owned);
    Ok(Some(match pick_asset(&assets) {
        Some((asset, certain)) => Latest {
            tag,
            published,
            url: asset.url,
            asset_name: asset.name,
            via: Via::Release,
            verify: !certain,
        },
        None => Latest { tag, published, url: s(&rel, "zipball_url"), asset_name: "source".into(), via: Via::Release, verify: false },
    }))
}

/// `encodeURIComponent`.
fn encode_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn tag_zip(repo: &str, tag: &str) -> String {
    format!("https://codeload.github.com/{repo}/zip/refs/tags/{}", encode_component(tag))
}

fn tag_latest(repo: &str, tag: &str, published: Option<String>) -> Latest {
    Latest { tag: tag.into(), published, url: tag_zip(repo, tag), asset_name: "source".into(), via: Via::Tag, verify: false }
}

/// Newest tag by date. GitHub's API lists tags in name order, but the Atom feed is newest-first
/// (and costs no API quota).
fn from_tags(repo: &str, token: &str) -> Result<Option<Latest>> {
    static ENTRY: OnceLock<Regex> = OnceLock::new();
    static TITLE: OnceLock<Regex> = OnceLock::new();
    static UPDATED: OnceLock<Regex> = OnceLock::new();
    if let Ok(mut res) = agent().get(format!("https://github.com/{repo}/tags.atom")).header("User-Agent", UA).call()
        && res.status().is_success()
            && let Ok(xml) = res.body_mut().read_to_string() {
                let Some(entry) = re(&ENTRY, r"(?s)<entry>(.*?)</entry>").captures(&xml) else { return Ok(None) };
                let entry = &entry[1];
                let Some(title) = re(&TITLE, r"(?s)<title>(.*?)</title>").captures(entry).map(|m| m[1].trim().to_owned())
                else {
                    return Ok(None); // repo exists but has no tags
                };
                let updated = re(&UPDATED, r"<updated>(.*?)</updated>").captures(entry).map(|m| m[1].to_owned());
                return Ok(Some(tag_latest(repo, &title, updated)));
            }
    // Fall back to the API.
    let Some(tags) = gh(&format!("/repos/{repo}/tags?per_page=1"), token)? else { return Ok(None) };
    Ok(tags.as_array().and_then(|a| a.first()).and_then(|t| t["name"].as_str()).map(|n| tag_latest(repo, n, None)))
}

fn from_code(repo: &str, token: &str) -> Result<Latest> {
    let not_found = || "Repository not found (is it private or misspelled?).".to_string();
    let commits = gh(&format!("/repos/{repo}/commits?per_page=1"), token)?.ok_or_else(not_found)?;
    let c = commits.as_array().and_then(|a| a.first()).ok_or_else(not_found)?;
    let sha = c["sha"].as_str().unwrap_or_default();
    Ok(Latest {
        tag: sha.chars().take(7).collect(),
        published: c["commit"]["committer"]["date"].as_str().map(str::to_owned),
        url: format!("https://codeload.github.com/{repo}/zip/{sha}"),
        asset_name: "source".into(),
        via: Via::Code,
        verify: false,
    })
}

/// Source-based fallback for when a release's zip is for another client.
pub fn get_source_fallback(repo: &str, token: &str) -> Result<Latest> {
    match from_tags(repo, token)? {
        Some(t) => Ok(t),
        None => from_code(repo, token),
    }
}

const STALE_SECS: i64 = 90 * 24 * 3600;

/// Seconds since the epoch for an ISO 8601 timestamp (`2024-05-01T12:00:00Z`, or with an offset).
pub fn parse_iso(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let num = |from: usize, len: usize| -> Option<i64> { s.get(from..from + len)?.parse().ok() };
    if b.len() < 19 {
        return None;
    }
    let (y, mo, d, h, mi, se) = (num(0, 4)?, num(5, 2)?, num(8, 2)?, num(11, 2)?, num(14, 2)?, num(17, 2)?);
    // Days from civil (Howard Hinnant).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let mut t = days * 86400 + h * 3600 + mi * 60 + se;
    if let Some(sign @ (b'+' | b'-')) = b.get(19).copied() {
        let off = num(20, 2)? * 3600 + num(23, 2).unwrap_or(0) * 60;
        t -= if sign == b'+' { off } else { -off };
    }
    Some(t)
}

/// `source` = releases | tags | code picks exactly that. `Auto` uses the latest release, unless a
/// tag is more than ~3 months newer (some projects stopped cutting releases but keep tagging).
pub fn get_latest(repo: &str, token: &str, source: Source) -> Result<Latest> {
    match source {
        Source::Releases => from_release(repo, token)?
            .ok_or_else(|| "This repository has no GitHub releases. Try the Tags or Latest code source.".into()),
        Source::Tags => from_tags(repo, token)?
            .ok_or_else(|| "This repository has no tags. Try the Latest code source.".into()),
        Source::Code => from_code(repo, token),
        Source::Auto => {
            let rel = from_release(repo, token)?;
            let tag = from_tags(repo, token)?;
            match (rel, tag) {
                (Some(r), Some(t)) => {
                    let at = |l: &Latest| l.published.as_deref().and_then(parse_iso).unwrap_or(0);
                    Ok(if at(&t) - at(&r) > STALE_SECS { t } else { r })
                }
                (Some(r), None) => Ok(r),
                (None, Some(t)) => Ok(t),
                (None, None) => from_code(repo, token),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repos_parse_from_urls_and_shorthand() {
        assert_eq!(parse_repo("https://github.com/Tercioo/Details-Damage-Meter/tree/v1").unwrap(), "Tercioo/Details-Damage-Meter");
        assert_eq!(parse_repo("owner/repo.git").unwrap(), "owner/repo");
        assert_eq!(parse_repo("git@github.com:a/b.git").unwrap(), "a/b");
        assert!(parse_repo("not a repo").is_err());
    }

    fn a(n: &str) -> Asset {
        Asset { name: n.into(), url: format!("https://x/{n}") }
    }

    #[test]
    fn assets_prefer_mainline_and_flag_other_clients() {
        let (p, certain) = pick_asset(&[a("Foo-classic.zip"), a("Foo-mainline.zip"), a("Foo.zip")]).unwrap();
        assert_eq!((p.name.as_str(), certain), ("Foo-mainline.zip", true));
        let (p, certain) = pick_asset(&[a("Foo-bcc.zip")]).unwrap();
        assert_eq!((p.name.as_str(), certain), ("Foo-bcc.zip", false));
        assert!(pick_asset(&[a("notes.txt")]).is_none());
    }

    #[test]
    fn iso_dates() {
        assert_eq!(parse_iso("1970-01-02T00:00:00Z"), Some(86400));
        assert_eq!(parse_iso("2024-05-01T12:00:00+02:00"), Some(parse_iso("2024-05-01T10:00:00Z").unwrap()));
        assert_eq!(encode_component("v1.0/rc 1"), "v1.0%2Frc%201");
    }
}

/// Talks to the real GitHub: `cargo test -- --ignored`.
#[cfg(test)]
mod network_tests {
    use super::*;

    const REPO: &str = "Tercioo/Details-Damage-Meter";

    #[test]
    #[ignore = "needs the network"]
    fn every_update_source_answers_for_a_real_repo() {
        for source in Source::ALL {
            let l = get_latest(REPO, "", source).unwrap_or_else(|e| panic!("{source:?}: {e}"));
            assert!(!l.tag.is_empty() && l.url.starts_with("https://"), "{source:?}: {l:?}");
            eprintln!("{:>9}: {} via {:?} ({}) published {:?}", source.label(), l.tag, l.via, l.asset_name, l.published);
        }
    }

    #[test]
    #[ignore = "needs the network"]
    fn a_missing_repo_is_a_clear_error_not_a_panic() {
        let e = get_latest("anomalyco/this-repo-does-not-exist-9d2f", "", Source::Auto).unwrap_err();
        assert!(e.contains("not found"), "{e}");
    }

    #[test]
    #[ignore = "needs the network"]
    fn a_release_zip_downloads_and_unpacks_into_a_temp_folder() {
        let l = get_latest(REPO, "", Source::Releases).unwrap();
        let addons = std::env::temp_dir().join(format!("wam-net-{}", std::process::id()));
        let r = crate::install::install_from(&l, &addons, "").unwrap_or_else(|e| panic!("{}", e.message()));
        eprintln!("installed {:?} notes {:?}", r.folders, r.notes);
        assert!(r.folders.iter().any(|f| f == "Details"), "{:?}", r.folders);
        assert!(addons.join("Details").join("Details.toc").exists());
        let _ = std::fs::remove_dir_all(addons);
    }
}
