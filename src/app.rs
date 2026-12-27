//! App state, and the glue between the UI thread and the blocking backend.
//!
//! Handlers run on the UI thread and never block: they flip some state (a spinner, a busy flag)
//! and hand the real work to a thread, which lands its answer back with `AppHandle::update`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::{AppHandle, Image, ImageCache, TextEdit, Tx};
use rune_kit::shell::PaneState;

use crate::github::{UA, agent};
use crate::model::{ActionResult, AddonView, FLAVOR, ScanResult, Settings, Source, Status};
use crate::service::Service;
use crate::store::{Store, data_dir};
use crate::wowicons;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Installed,
    Updates,
    Link,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Working {
    Idle,
    Checking { done: usize, total: usize },
    Updating { done: usize, total: usize },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Appearance {
    Auto,
    Light,
    Dark,
}

pub struct ToastItem {
    pub id: u64,
    pub ok: bool,
    pub message: String,
    pub expires: f64,
}

pub enum IconSlot {
    Loading,
    Ready(Image),
    Failed,
}

/// Which menu on an addon row is open.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RowMenu {
    More(String),
    Source(String),
}

pub struct App {
    pub handle: Option<AppHandle<App>>,
    pub backend: Option<Backend>,
    pub images: Option<Arc<ImageCache>>,

    // data
    pub scan: ScanResult,
    pub addons: Vec<AddonView>,
    pub settings: Settings,
    pub loaded: bool,
    pub busy: HashSet<i64>,
    pub working: Working,
    /// Indexes into `addons` that the page and search show.
    pub visible: Vec<usize>,
    pub icons: HashMap<String, IconSlot>,

    // ui
    pub page: Page,
    pub sidebar: PaneState,
    pub search: TextEdit,
    pub link: TextEdit,
    pub link_working: bool,
    pub root: TextEdit,
    pub token: TextEdit,
    pub token_shown: bool,
    pub toasts: Vec<ToastItem>,
    pub toast_seq: u64,
    pub clock: f64,
    pub menu: Option<RowMenu>,
    /// The addon whose inline "link to GitHub" form is open, and its field.
    pub linking: Option<String>,
    pub link_inline: TextEdit,
    /// The addon waiting on an uninstall confirmation.
    pub confirm: Option<String>,
    pub interval_open: bool,

    // appearance
    pub appearance: Appearance,
    pub reduce_motion: bool,
    pub speed: f32,
}

impl Default for App {
    fn default() -> Self {
        App {
            handle: None,
            backend: None,
            images: None,
            scan: ScanResult::default(),
            addons: vec![],
            settings: Settings::default(),
            loaded: false,
            busy: HashSet::new(),
            working: Working::Idle,
            visible: vec![],
            icons: HashMap::new(),
            page: Page::Installed,
            sidebar: PaneState::new(248.0).range(200.0, 360.0),
            search: TextEdit::new(""),
            link: TextEdit::new(""),
            link_working: false,
            root: TextEdit::new(Settings::default().wow_root),
            token: TextEdit::new(""),
            token_shown: false,
            toasts: vec![],
            toast_seq: 0,
            clock: 0.0,
            menu: None,
            linking: None,
            link_inline: TextEdit::new(""),
            confirm: None,
            interval_open: false,
            appearance: Appearance::Auto,
            reduce_motion: false,
            speed: 0.5,
        }
    }
}

pub const TOAST_SECS: f64 = 6.0;

impl App {
    /// The state a window opens with: cheap, and with no backend yet. The database opens after the
    /// first frame (`attach`), so launch isn't held up by it.
    pub fn new(handle: AppHandle<App>) -> App {
        App { handle: Some(handle), ..App::default() }
    }

    /// Take the backend and the saved settings it read.
    pub fn attach(&mut self, backend: Backend) {
        let settings = backend.svc.settings();
        self.root = TextEdit::new(settings.wow_root.clone());
        self.token = TextEdit::new(settings.github_token.clone());
        self.settings = settings;
        self.backend = Some(backend);
    }

    /// Open the backend now, on this thread (snapshot scenes that read the real folder).
    fn ensure_backend(&mut self) {
        if self.backend.is_none()
            && let Some(h) = self.handle.clone() {
                self.attach(Backend::new(h));
            }
    }

    // ----- data -----

    pub fn apply(&mut self, scan: ScanResult, list: Vec<AddonView>) {
        self.scan = scan;
        self.apply_list(list);
        self.loaded = true;
    }

    pub fn apply_list(&mut self, list: Vec<AddonView>) {
        self.addons = list;
        self.rebuild_filter();
        self.request_icons();
    }

    pub fn updates(&self) -> usize {
        self.addons.iter().filter(|a| a.status == Status::Update).count()
    }

    pub fn find(&self, key: &str) -> Option<&AddonView> {
        self.addons.iter().find(|a| a.key == key)
    }

    /// Recompute which addons the page and the search box show.
    pub fn rebuild_filter(&mut self) {
        let q = self.search.text.trim().to_lowercase();
        let updates_only = self.page == Page::Updates;
        self.visible = (0..self.addons.len())
            .filter(|&i| {
                let a = &self.addons[i];
                (!updates_only || a.status == Status::Update)
                    && (q.is_empty() || format!("{} {} {}", a.name, a.author, a.repo.as_deref().unwrap_or("")).to_lowercase().contains(&q))
            })
            .collect();
    }

    pub fn go(&mut self, page: Page) {
        self.page = page;
        self.menu = None;
        self.rebuild_filter();
    }

    fn request_icons(&mut self) {
        let Some(b) = &self.backend else { return };
        for a in &self.addons {
            if self.icons.contains_key(&a.folder) {
                continue;
            }
            self.icons.insert(a.folder.clone(), IconSlot::Loading);
            let _ = b.icons.send((a.folder.clone(), wowicons::candidate_urls(a)));
        }
    }

    pub fn set_icon(&mut self, folder: String, bytes: Option<Vec<u8>>) {
        let slot = match (bytes, &self.images) {
            (Some(b), Some(cache)) => IconSlot::Ready(cache.load(b)),
            _ => IconSlot::Failed,
        };
        self.icons.insert(folder, slot);
    }

    // ----- toasts -----

    pub fn toast(&mut self, r: &ActionResult, tx: &mut Tx) {
        self.toast_seq += 1;
        self.toasts.push(ToastItem { id: self.toast_seq, ok: r.ok, message: r.message.clone(), expires: self.clock + TOAST_SECS });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        tx.wake_after(Duration::from_secs_f64(TOAST_SECS + 0.05));
    }

    pub fn dismiss_toast(&mut self, id: u64) {
        self.toasts.retain(|t| t.id != id);
    }

    // ----- actions (each hands its work to a thread) -----

    pub fn refresh(&self) {
        let Some(b) = &self.backend else { return };
        b.task(|svc, _| {
            let (scan, list) = (svc.scan(), svc.list());
            (None, Some((scan, list)))
        });
    }

    pub fn check_all(&mut self) {
        let Some(b) = self.backend.clone() else { return };
        self.working = Working::Checking { done: 0, total: self.addons.iter().filter(|a| a.link_id.is_some()).count() };
        let h = b.handle.clone();
        b.task(move |svc, _| {
            let r = svc.check_all(&|done, total| {
                let list = svc.list();
                h.update(move |s, _| {
                    s.working = Working::Checking { done, total };
                    s.apply_list(list);
                });
            });
            (Some(r), Some((svc.scan(), svc.list())))
        });
        // `working` goes back to idle when the task lands (see `Backend::task`).
    }

    pub fn update_all(&mut self) {
        let Some(b) = self.backend.clone() else { return };
        self.working = Working::Updating { done: 0, total: self.updates() };
        let h = b.handle.clone();
        b.task(move |svc, _| {
            let r = svc.update_all(&|done, total| {
                let list = svc.list();
                h.update(move |s, _| {
                    s.working = Working::Updating { done, total };
                    s.apply_list(list);
                });
            });
            (Some(r), Some((svc.scan(), svc.list())))
        });
    }

    pub fn check(&self, id: i64) {
        if let Some(b) = &self.backend {
            b.task(move |svc, _| (Some(svc.check_busy(id)), Some((svc.scan(), svc.list()))));
        }
    }

    pub fn update(&self, id: i64) {
        if let Some(b) = &self.backend {
            b.task(move |svc, _| (Some(svc.update(id)), Some((svc.scan(), svc.list()))));
        }
    }

    pub fn set_source(&self, id: i64, source: Source) {
        if let Some(b) = &self.backend {
            b.task(move |svc, _| (Some(svc.set_source(id, source)), Some((svc.scan(), svc.list()))));
        }
    }

    pub fn unlink(&self, id: i64) {
        if let Some(b) = &self.backend {
            b.task(move |svc, _| (Some(svc.unlink(id)), Some((svc.scan(), svc.list()))));
        }
    }

    pub fn uninstall(&mut self, key: &str) {
        let Some(a) = self.find(key) else { return };
        let (folders, id) = (a.folders.clone(), a.link_id);
        if let Some(b) = &self.backend {
            b.task(move |svc, _| (Some(svc.uninstall(&folders, id)), Some((svc.scan(), svc.list()))));
        }
    }

    /// Link `repo` to an addon already on disk (`folder`), or install it fresh (`None`).
    pub fn link_repo(&mut self, repo: String, folder: Option<String>, from_page: bool) {
        let Some(b) = self.backend.clone() else { return };
        if from_page {
            self.link_working = true;
        }
        let h = b.handle.clone();
        std::thread::spawn({
            let b = b.clone();
            move || {
                let r = b.svc.link(&repo, folder.as_deref());
                let (scan, list) = (b.svc.scan(), b.svc.list());
                h.update(move |s, tx| {
                    s.link_working = false;
                    if r.ok {
                        s.link.replace_text("");
                        s.linking = None;
                    }
                    s.apply(scan, list);
                    s.toast(&r, tx);
                });
            }
        });
    }

    pub fn save_settings(&mut self) {
        let settings = self.settings.clone();
        if let Some(b) = &self.backend {
            let svc = b.svc.clone();
            std::thread::spawn(move || svc.set_settings(&settings));
        }
    }

    pub fn set_wow_root(&mut self, path: String) {
        self.settings.wow_root = path.clone();
        self.root.replace_text(&path);
        self.save_settings();
        self.refresh();
    }

    /// Read the real WoW folder and links now, on this thread: for the `real` snapshot scene.
    pub fn load_real(&mut self) {
        self.ensure_backend();
        if let Some(b) = &self.backend {
            let (scan, list) = (b.svc.scan(), b.svc.list());
            self.apply(scan, list);
        }
    }

    // ----- demo data for headless snapshots -----

    /// A realistic set of addons in every state, so `--snap` has something to draw.
    pub fn load_demo(&mut self) {
        self.ensure_backend(); // so the WoW icons load (and cache) as they do in the real app
        let a =|name: &str, folder: &str, author: &str, notes: &str, repo: Option<&str>, status: Status, ver: &str, latest: Option<&str>| {
            let linked = repo.is_some();
            AddonView {
                key: format!("{FLAVOR}:{folder}"),
                folder: folder.into(),
                folders: vec![folder.into()],
                name: name.into(),
                author: author.into(),
                version: ver.into(),
                notes: notes.into(),
                wow_icon: None,
                github_hint: (!linked && status == Status::Unlinked).then(|| "Nevcairiel/GatherMate2".to_owned()),
                link_id: linked.then_some(1),
                source: Source::Auto,
                repo: repo.map(str::to_owned),
                installed_tag: linked.then(|| ver.to_owned()),
                latest_tag: latest.map(str::to_owned),
                latest_published: latest.map(|_| "2026-10-28T09:30:00Z".to_owned()),
                last_checked: linked.then(|| crate::util::now_ms() - 12 * 60_000),
                status,
                error: (status == Status::Error).then(|| "GitHub rate limit reached. Add a token in Settings.".to_owned()),
            }
        };
        let mut list = vec![
            a("Details! Damage Meter", "Details", "Terciob", "Essential damage and healing meter for raids and dungeons.", Some("Tercioo/Details-Damage-Meter"), Status::Update, "v12.0.4", Some("v12.0.7")),
            a("Deadly Boss Mods", "DBM-Core", "MysticalOS", "Boss encounter timers, alerts and warnings.", Some("DeadlyBossMods/DeadlyBossMods"), Status::Current, "12.0.31", Some("12.0.31")),
            a("WeakAuras", "WeakAuras", "The WeakAuras Team", "Display graphics and information from buffs, cooldowns and more.", Some("WeakAuras/WeakAuras2"), Status::Update, "5.19.2", Some("5.19.4")),
            a("Plater Nameplates", "Plater", "Tercioo", "Highly customisable nameplates with scripting.", Some("Tercioo/Plater-Nameplates"), Status::Current, "v600", Some("v600")),
            a("Baganator", "Baganator", "plusmouse", "A single-window bag and bank replacement.", Some("plusmouse/Baganator"), Status::Current, "v0.22", Some("v0.22")),
            a("Questie", "Questie", "Aero", "Shows quest givers, objectives and turn-ins on your map.", Some("Questie/Questie"), Status::Error, "9.4.1", None),
            a("Auctionator", "Auctionator", "Borjamacare", "Faster auction house searching and posting.", Some("TheMouseNest/Auctionator"), Status::Unchecked, "10.2.4", None),
            a("GatherMate2", "GatherMate2", "Kagaro", "Tracks herbs, ore and other gathered nodes on the map.", None, Status::Unlinked, "1.50", None),
            a("Bartender4", "Bartender4", "Nevcairiel", "Action bar replacement with full layout control.", None, Status::Unlinked, "4.16.1", None),
        ];
        for (i, a) in list.iter_mut().filter(|a| a.repo.is_some()).enumerate() {
            a.link_id = Some(i as i64 + 1);
        }
        list[0].folders.extend(["Details_Streamer".into(), "Details_RaidCheck".into()]);
        list[1].folders.extend(["DBM-GUI".into(), "DBM-StatusBarTimers".into()]);
        self.scan = ScanResult { root: self.settings.wow_root.clone(), root_exists: true, forever_found: true };
        self.apply_list(list);
        self.loaded = true;
        self.busy.insert(3); // WeakAuras, mid-update
    }
}

// ---------------------------------------------------------------------------------------------

type TaskOut = (Option<ActionResult>, Option<(ScanResult, Vec<AddonView>)>);

/// Everything the UI needs from the outside world: the service, and the means to land answers.
#[derive(Clone)]
pub struct Backend {
    pub svc: Arc<Service>,
    pub handle: AppHandle<App>,
    icons: Sender<(String, Vec<String>)>,
}

impl Backend {
    pub fn new(handle: AppHandle<App>) -> Backend {
        let db = data_dir().join("addons.db");
        let store = Store::open(&db).or_else(|_| Store::memory()).expect("an in-memory database always opens");
        let svc = Arc::new(Service::new(store));
        {
            let h = handle.clone();
            svc.set_on_busy(move |ids| h.update(move |s, _| s.busy = ids.into_iter().collect()));
        }
        let (icons, rx) = mpsc::channel::<(String, Vec<String>)>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..4 {
            let (rx, h) = (rx.clone(), handle.clone());
            std::thread::spawn(move || {
                loop {
                    let job = rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
                    let Ok((folder, urls)) = job else { return };
                    let bytes = urls.iter().find_map(|u| fetch_icon(u));
                    h.update(move |s, _| s.set_icon(folder, bytes));
                }
            });
        }
        Backend { svc, handle, icons }
    }

    /// Run `f` on a thread; land its message and fresh list on the UI thread, and settle the
    /// "working" state.
    pub fn task(&self, f: impl FnOnce(&Service, &AppHandle<App>) -> TaskOut + Send + 'static) {
        let (svc, h) = (self.svc.clone(), self.handle.clone());
        std::thread::spawn(move || {
            let (result, data) = f(&svc, &h);
            h.update(move |s, tx| {
                s.working = Working::Idle;
                if let Some((scan, list)) = data {
                    s.apply(scan, list);
                }
                if let Some(r) = result {
                    s.toast(&r, tx);
                }
            });
        });
    }

    /// First load, then the scheduled check (and install, when auto-update is on).
    pub fn start(&self) {
        let (svc, h) = (self.svc.clone(), self.handle.clone());
        std::thread::spawn(move || {
            let (scan, list) = (svc.scan(), svc.list());
            h.update_if(move |s, tx| {
                tx.instant(); // the first answer lands without animating
                s.apply(scan, list);
                true
            });
            std::thread::sleep(Duration::from_secs(4));
            loop {
                let refresh = |_: usize, _: usize| {
                    let list = svc.list();
                    h.update(move |s, _| s.apply_list(list));
                };
                if let Some(r) = svc.auto_tick(&refresh) {
                    let (scan, list) = (svc.scan(), svc.list());
                    h.update(move |s, tx| {
                        s.apply(scan, list);
                        if !r.ok {
                            s.toast(&r, tx);
                        }
                    });
                }
                let minutes = svc.settings().check_interval_min.max(1);
                let mut waited = 0;
                while waited < minutes * 60 {
                    std::thread::sleep(Duration::from_secs(5));
                    waited += 5;
                    if svc.settings().check_interval_min.max(1) != minutes {
                        break;
                    }
                }
            }
        });
    }
}

fn cache_path(url: &str) -> PathBuf {
    let name: String = url.rsplit("//").next().unwrap_or(url).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    data_dir().join("icon-cache-rune").join(name)
}

/// An icon's bytes: from the disk cache, else the network (then cached).
fn fetch_icon(url: &str) -> Option<Vec<u8>> {
    let path = cache_path(url);
    if let Ok(b) = std::fs::read(&path)
        && !b.is_empty() {
            return Some(b);
        }
    let mut res = agent().get(url).header("User-Agent", UA).call().ok()?;
    if !res.status().is_success() {
        return None;
    }
    let bytes = res.body_mut().with_config().limit(4 * 1024 * 1024).read_to_vec().ok()?;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, &bytes);
    Some(bytes)
}
