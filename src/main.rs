// Release builds are a plain window app: no console beside it. Debug builds keep the console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod github;
mod icons;
mod install;
mod model;
mod service;
mod store;
mod theme;
mod ui;
mod util;
mod wow;
mod wowicons;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rune::{AppSpec, ImageCache, Tx, Waker};

use app::{App, Backend};

fn setup(s: &mut App, waker: Waker) {
    s.images = Some(Arc::new(ImageCache::new(waker)));
}

/// Expire toasts. Returns true only when one went, so an idle window draws nothing.
fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    s.clock = now;
    let before = s.toasts.len();
    s.toasts.retain(|t| t.expires > now);
    if let Some(next) = s.toasts.iter().map(|t| t.expires).reduce(f64::min) {
        tx.wake_after(std::time::Duration::from_secs_f64((next - now).max(0.05)));
    }
    s.toasts.len() != before
}

fn main() {
    let spec = AppSpec::<App> {
        min_size: Some((860.0, 540.0)),
        fonts: theme::FONTS,
        families: theme::FAMILIES,
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(ui::on_key),
        scenes: &[("real", |s| s.load_real()), ("demo", |s| s.load_demo()),("demo-updates", |s| {
            s.load_demo();
            s.go(app::Page::Updates);
        }), ("demo-link", |s| {
            s.load_demo();
            s.go(app::Page::Link);
        }), ("demo-settings", |s| {
            s.load_demo();
            s.go(app::Page::Settings);
        })],
        ..AppSpec::new("WoW Forever Addon Manager", (1120.0, 740.0), App::default, ui::view)
    };
    let application = rune::App::new(spec).chrome(ui::chrome());
    let handle = application.handle();
    let (init_handle, ready_handle) = (handle.clone(), handle);
    let started = Arc::new(AtomicBool::new(false));
    application
        .init(move || App::new(init_handle))
        // Slow work waits for the first frame: open the database and the icon workers, hand them to
        // the app, then load the addons and start the update schedule.
        .on_ready(move |_| {
            if started.swap(true, Ordering::SeqCst) {
                return;
            }
            let h = ready_handle.clone();
            std::thread::spawn(move || {
                let backend = Backend::new(h.clone());
                let attached = backend.clone();
                h.update(move |s, _| s.attach(attached));
                backend.start();
            });
        })
        .run();
}
