//! Link, check, update. Everything here blocks, so the UI runs it on worker threads.
//! Port of `src/main/service.ts`.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::github::{self, Latest, get_latest, get_source_fallback, parse_repo};
use crate::install::{InstallError, install_from, remove_folders};
use crate::model::{ActionResult, AddonView, FLAVOR, ScanResult, Settings, Source, Status};
use crate::store::{LinkPatch, LinkRow, Store};
use crate::wow::{Discovered, addons_dir, discover_folders, group_discovered, scan_root};

/// `v1.2` and `1.2` are the same version.
fn norm(v: &str) -> String {
    let v = v.trim().to_lowercase();
    match v.strip_prefix('v') {
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit()) => rest.to_owned(),
        _ => v,
    }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub struct Service {
    store: Mutex<Store>,
    busy: Mutex<HashSet<i64>>,
    on_busy: Mutex<Box<dyn Fn(Vec<i64>) + Send + Sync>>,
}

impl Service {
    pub fn new(store: Store) -> Service {
        Service { store: Mutex::new(store), busy: Mutex::default(), on_busy: Mutex::new(Box::new(|_| {})) }
    }

    pub fn set_on_busy(&self, f: impl Fn(Vec<i64>) + Send + Sync + 'static) {
        *self.on_busy.lock().unwrap() = Box::new(f);
    }

    fn store<T>(&self, f: impl FnOnce(&Store) -> T) -> T {
        f(&self.store.lock().unwrap())
    }

    // ----- settings / scan -----
    pub fn settings(&self) -> Settings {
        self.store(|s| s.get_settings())
    }

    pub fn set_settings(&self, s: &Settings) {
        let _ = self.store(|st| st.set_settings(s));
    }

    pub fn scan(&self) -> ScanResult {
        scan_root(&self.settings().wow_root)
    }

    // ----- views -----
    pub fn list(&self) -> Vec<AddonView> {
        let wow_root = self.settings().wow_root;
        if !scan_root(&wow_root).forever_found {
            return vec![];
        }
        let links = self.store(|s| s.list_links()).unwrap_or_default();
        let found = discover_folders(&wow_root);
        let by_name: HashMap<String, &Discovered> = found.iter().map(|d| (d.folder.to_lowercase(), d)).collect();
        let mut claimed: HashSet<String> = HashSet::new();
        let mut views = Vec::new();

        for l in &links {
            let present: Vec<&Discovered> = l.folders.iter().filter_map(|f| by_name.get(&f.to_lowercase()).copied()).collect();
            claimed.extend(present.iter().map(|d| d.folder.to_lowercase()));
            claimed.extend(l.folders.iter().map(|f| f.to_lowercase()));
            views.push(linked_view(l, present.first().copied(), &present));
        }

        let rest: Vec<Discovered> = found.iter().filter(|d| !claimed.contains(&d.folder.to_lowercase())).cloned().collect();
        for g in group_discovered(&rest) {
            views.push(AddonView {
                key: format!("{FLAVOR}:{}", g.main.folder),
                folder: g.main.folder.clone(),
                folders: g.folders(),
                name: g.main.name,
                author: g.main.author,
                version: g.main.version,
                notes: g.main.notes,
                wow_icon: g.main.wow_icon,
                github_hint: g.main.github_hint,
                link_id: None,
                source: Source::Auto,
                repo: None,
                installed_tag: None,
                latest_tag: None,
                latest_published: None,
                last_checked: None,
                status: Status::Unlinked,
                error: None,
            });
        }
        views
    }

    // ----- busy tracking -----
    fn with_busy<T>(&self, id: i64, f: impl FnOnce() -> T) -> T {
        let announce = |set: &HashSet<i64>| (self.on_busy.lock().unwrap())(set.iter().copied().collect());
        {
            let mut b = self.busy.lock().unwrap();
            b.insert(id);
            announce(&b);
        }
        let out = f();
        let mut b = self.busy.lock().unwrap();
        b.remove(&id);
        announce(&b);
        out
    }

    // ----- linking -----
    /// Link `repo_input` for a folder already on disk, or install it fresh when `folder` is `None`.
    pub fn link(&self, repo_input: &str, folder: Option<&str>) -> ActionResult {
        let repo = match parse_repo(repo_input) {
            Ok(r) => r,
            Err(e) => return ActionResult::err(e),
        };
        if self.store(|s| s.find_link(&repo)).ok().flatten().is_some() {
            return ActionResult::err(format!("{repo} is already linked."));
        }
        let wow_root = self.settings().wow_root;
        let folders: Vec<String> = match folder {
            Some(f) => group_discovered(&discover_folders(&wow_root))
                .into_iter()
                .find(|g| g.main.folder == f)
                .map_or_else(|| vec![f.to_owned()], |g| g.folders()),
            None => vec![],
        };
        let Ok(id) = self.store(|s| s.add_link(&repo, &folders)) else {
            return ActionResult::err("Could not save the link.");
        };
        let checked = self.check(id);
        if !checked.ok {
            let _ = self.store(|s| s.delete_link(id));
            return checked;
        }
        if folder.is_none() {
            let r = self.update(id);
            if !r.ok {
                let _ = self.store(|s| s.delete_link(id));
                return r;
            }
            return ActionResult::ok(format!("Linked and installed {repo}."));
        }
        // Existing install: if the .toc version already equals the release, record it as current.
        if let (Ok(Some(l)), Some(main)) =
            (self.store(|s| s.get_link(id)), discover_folders(&wow_root).into_iter().find(|d| Some(d.folder.as_str()) == folder))
            && l.latest_tag.as_deref().is_some_and(|t| norm(&main.version) == norm(t)) {
                let _ = self.store(|s| s.update_link(id, LinkPatch { installed_tag: Some(l.latest_tag.clone()), ..Default::default() }));
            }
        ActionResult::ok(format!("Linked {repo}."))
    }

    /// `check`, shown as busy while it runs.
    pub fn check_busy(&self, id: i64) -> ActionResult {
        self.with_busy(id, || self.check(id))
    }

    /// Change where updates come from, then re-check against the new source.
    pub fn set_source(&self, id: i64, source: Source) -> ActionResult {
        self.with_busy(id, || self.set_source_inner(id, source))
    }

    fn set_source_inner(&self, id: i64, source: Source) -> ActionResult {
        let _ = self.store(|s| {
            s.update_link(
                id,
                LinkPatch {
                    source: Some(source),
                    latest_tag: Some(None),
                    latest_published: Some(None),
                    error: Some(None),
                    ..Default::default()
                },
            )
        });
        self.check(id)
    }

    pub fn unlink(&self, id: i64) -> ActionResult {
        let _ = self.store(|s| s.delete_link(id));
        ActionResult::ok("Unlinked. Files were left in place.")
    }

    pub fn uninstall(&self, folders: &[String], link_id: Option<i64>) -> ActionResult {
        remove_folders(&addons_dir(&self.settings().wow_root), folders);
        if let Some(id) = link_id {
            let _ = self.store(|s| s.delete_link(id));
        }
        ActionResult::ok("Addon removed.")
    }

    // ----- checking & updating -----
    pub fn check(&self, id: i64) -> ActionResult {
        let Ok(Some(l)) = self.store(|s| s.get_link(id)) else { return ActionResult::err("Link not found.") };
        let token = self.settings().github_token;
        match get_latest(&l.repo, &token, l.source) {
            Ok(latest) => {
                let _ = self.store(|s| {
                    s.update_link(
                        id,
                        LinkPatch {
                            latest_tag: Some(Some(latest.tag.clone())),
                            latest_published: Some(latest.published.clone()),
                            last_checked: Some(Some(now_ms())),
                            error: Some(None),
                            ..Default::default()
                        },
                    )
                });
                ActionResult::ok(format!("{}: latest is {}.", l.repo, latest.tag))
            }
            Err(e) => {
                let _ = self.store(|s| s.update_link(id, LinkPatch { last_checked: Some(Some(now_ms())), error: Some(Some(e.clone())), ..Default::default() }));
                ActionResult::err(format!("{}: {e}", l.repo))
            }
        }
    }

    /// Check every link, four at a time (small batches keep GitHub happy). `after_each` runs as
    /// each addon finishes so the UI can refresh while the rest are in flight.
    pub fn check_all(&self, after_each: &(dyn Fn(usize, usize) + Sync)) -> ActionResult {
        let links = self.store(|s| s.list_links()).unwrap_or_default();
        let total = links.len();
        let done = Mutex::new(0usize);
        let mut failed = 0;
        for batch in links.chunks(4) {
            let results: Vec<ActionResult> = std::thread::scope(|sc| {
                let handles: Vec<_> = batch
                    .iter()
                    .map(|l| {
                        sc.spawn(|| {
                            let r = self.with_busy(l.id, || self.check(l.id));
                            let n = {
                                let mut d = done.lock().unwrap();
                                *d += 1;
                                *d
                            };
                            after_each(n, total);
                            r
                        })
                    })
                    .collect();
                handles.into_iter().map(|h| h.join().unwrap_or_else(|_| ActionResult::err("check panicked"))).collect()
            });
            failed += results.iter().filter(|r| !r.ok).count();
        }
        let upd = self.list().iter().filter(|a| a.status == Status::Update).count();
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        ActionResult {
            ok: failed == 0,
            message: format!(
                "Checked {total} linked addon{}: {upd} update{} available{}",
                plural(total),
                plural(upd),
                if failed > 0 { format!(", {failed} failed.") } else { ".".into() }
            ),
        }
    }

    pub fn update(&self, id: i64) -> ActionResult {
        let Ok(Some(l)) = self.store(|s| s.get_link(id)) else { return ActionResult::err("Link not found.") };
        let settings = self.settings();
        self.with_busy(id, || match self.install_latest(&l, &settings) {
            Ok(msg) => ActionResult::ok(msg),
            Err(e) => {
                let _ = self.store(|s| s.update_link(id, LinkPatch { error: Some(Some(e.clone())), ..Default::default() }));
                ActionResult::err(format!("{}: {e}", l.repo))
            }
        })
    }

    fn install_latest(&self, l: &LinkRow, settings: &Settings) -> Result<String, String> {
        let addons = addons_dir(&settings.wow_root);
        let token = &settings.github_token;
        let mut latest: Latest = get_latest(&l.repo, token, l.source)?;
        let mut result = install_from(&latest, &addons, token);
        if let Err(InstallError::WrongClient(msg)) = &result {
            if l.source != Source::Auto {
                return Err(format!("{msg} Try the Tags or Latest code source."));
            }
            // The release zip is for another client; the repo source usually has the multi-client toc.
            latest = get_source_fallback(&l.repo, token)?;
            result = install_from(&latest, &addons, token);
            if let Ok(r) = &mut result {
                r.notes.insert(0, "The release zip was built for another client, so this was installed from source.".into());
            }
        }
        let done = result.map_err(|e| e.message().to_owned())?;
        // Remove folders an older version shipped that this release dropped.
        let stale: Vec<String> =
            l.folders.iter().filter(|f| !done.folders.iter().any(|n| n.eq_ignore_ascii_case(f))).cloned().collect();
        remove_folders(&addons, &stale);
        let _ = self.store(|s| {
            s.update_link(
                l.id,
                LinkPatch {
                    folders: Some(done.folders.clone()),
                    installed_tag: Some(Some(latest.tag.clone())),
                    latest_tag: Some(Some(latest.tag.clone())),
                    latest_published: Some(latest.published.clone()),
                    last_checked: Some(Some(now_ms())),
                    error: Some(None),
                    ..Default::default()
                },
            )
        });
        let note = if done.notes.is_empty() { String::new() } else { format!(" Note: {}", done.notes.join(" ")) };
        Ok(format!("{} updated to {}.{note}", l.repo, latest.tag))
    }

    /// Update everything that has an update, one at a time. `progress(done, total)` runs after each.
    pub fn update_all(&self, progress: &dyn Fn(usize, usize)) -> ActionResult {
        let todo: Vec<i64> =
            self.list().iter().filter(|a| a.status == Status::Update).filter_map(|a| a.link_id).collect();
        let total = todo.len();
        let mut failed = 0;
        progress(0, total);
        for (i, id) in todo.iter().enumerate() {
            if !self.update(*id).ok {
                failed += 1;
            }
            progress(i + 1, total);
        }
        ActionResult {
            ok: failed == 0,
            message: if total > 0 {
                format!("Updated {} of {total} addons.", total - failed)
            } else {
                "Everything is already up to date.".into()
            },
        }
    }

    /// Scheduled run: always check; install only when auto-update is on.
    pub fn auto_tick(&self, refresh: &(dyn Fn(usize, usize) + Sync)) -> Option<ActionResult> {
        let s = self.settings();
        if !Path::new(&s.wow_root).exists() {
            return None;
        }
        let checked = self.check_all(refresh);
        if s.auto_update {
            return Some(self.update_all(&|a, b| refresh(a, b)));
        }
        Some(checked)
    }
}

fn linked_view(l: &LinkRow, main: Option<&Discovered>, present: &[&Discovered]) -> AddonView {
    let (owner, repo_name) = l.repo.split_once('/').unwrap_or(("", &l.repo));
    let status = match main {
        None => Status::Missing,
        Some(_) if l.latest_tag.is_none() => {
            if l.error.is_some() {
                Status::Error
            } else {
                Status::Unchecked
            }
        }
        Some(m) => {
            let installed = l.installed_tag.as_deref().unwrap_or(&m.version);
            if norm(installed) == norm(l.latest_tag.as_deref().unwrap_or("")) { Status::Current } else { Status::Update }
        }
    };
    AddonView {
        key: format!("{FLAVOR}:#{}", l.id),
        folder: main.map(|m| m.folder.clone()).or_else(|| l.folders.first().cloned()).unwrap_or_else(|| repo_name.to_owned()),
        folders: if present.is_empty() { l.folders.clone() } else { present.iter().map(|d| d.folder.clone()).collect() },
        name: main.map_or_else(|| repo_name.to_owned(), |m| m.name.clone()),
        author: main.map(|m| m.author.clone()).filter(|a| !a.is_empty()).unwrap_or_else(|| owner.to_owned()),
        version: main.map(|m| m.version.clone()).unwrap_or_default(),
        notes: main.map(|m| m.notes.clone()).unwrap_or_default(),
        wow_icon: main.and_then(|m| m.wow_icon.clone()),
        github_hint: None,
        link_id: Some(l.id),
        source: l.source,
        repo: Some(l.repo.clone()),
        installed_tag: l.installed_tag.clone(),
        latest_tag: l.latest_tag.clone(),
        latest_published: l.latest_published.clone(),
        last_checked: l.last_checked,
        status,
        error: l.error.clone(),
    }
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn ok<T: Send + Sync>() {}
    ok::<Service>();
    let _ = github::UA;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_ignoring_a_leading_v() {
        assert_eq!(norm("v1.2.3"), norm(" 1.2.3 "));
        assert_ne!(norm("v1.2.3"), norm("1.2.4"));
        assert_eq!(norm("version"), "version", "only v<digit> is stripped");
    }

    #[test]
    fn status_follows_installed_vs_latest() {
        let mut l = LinkRow {
            id: 1,
            repo: "a/b".into(),
            source: Source::Auto,
            folders: vec!["B".into()],
            installed_tag: Some("v1".into()),
            latest_tag: Some("1".into()),
            latest_published: None,
            last_checked: None,
            error: None,
        };
        let d = Discovered {
            folder: "B".into(),
            name: "B".into(),
            author: String::new(),
            version: "0".into(),
            notes: String::new(),
            wow_icon: None,
            github_hint: None,
            deps: vec![],
        };
        assert_eq!(linked_view(&l, Some(&d), &[&d]).status, Status::Current);
        l.latest_tag = Some("2".into());
        assert_eq!(linked_view(&l, Some(&d), &[&d]).status, Status::Update);
        assert_eq!(linked_view(&l, None, &[]).status, Status::Missing);
        l.latest_tag = None;
        l.error = Some("x".into());
        assert_eq!(linked_view(&l, Some(&d), &[&d]).status, Status::Error);
    }
}
