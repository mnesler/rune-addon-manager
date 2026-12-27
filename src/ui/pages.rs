//! The four pages' bodies: the addon list (Installed and Updates), Link Addon, and Settings.

use std::borrow::Cow;

use rune::{El, GrowthSpec, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, IconButton, IconButtonVariant, Kit, Progress, SegmentedControl, Select, Switch, TextInput, glyphs};

use super::card::card;
use super::parts::{banner, heading, section, setting_row};
use crate::app::{App, Appearance, Page, Working};
use crate::icons;
use crate::model::{FLAVOR, FLAVOR_LABEL, Status};
use crate::util::plural;

pub const INTERVALS: [(u32, &str); 5] =
    [(15, "Every 15 minutes"), (30, "Every 30 minutes"), (60, "Every hour"), (180, "Every 3 hours"), (360, "Every 6 hours")];

/// Warnings about the game folder, shown above every page.
pub fn folder_banner(s: &App, k: &Kit) -> Option<El> {
    if !s.loaded {
        return None;
    }
    let open_settings = Button::new("Open Settings").variant(ButtonVariant::Ghost).on_press(|s: &mut App| s.go(Page::Settings)).build(k);
    if !s.scan.root_exists {
        return Some(banner(k, &k.c.danger, &icons::ALERT, format!("World of Warcraft folder not found at {}.", s.scan.root), Some(open_settings)));
    }
    if !s.scan.forever_found {
        return Some(banner(k, &k.c.warning, &icons::ALERT, format!("No {FLAVOR} client folder in {}.", s.scan.root), Some(open_settings)));
    }
    None
}

/// Installed and Updates: a heading, an update progress bar while one runs, and the rows.
pub fn list_page(s: &App, k: &Kit, dark: bool) -> El {
    let updates_page = s.page == Page::Updates;
    let linked = s.addons.iter().filter(|a| a.link_id.is_some()).count();
    let (title, sub) = if updates_page {
        ("Available Updates", format!("{} ready to update", s.updates()))
    } else {
        ("Installed Addons", format!("{} found, {linked} linked to GitHub", plural(s.addons.len(), "addon", "addons")))
    };
    let mut page = col().key("list-page").w_full().h_full().min_h(0.0).padding(24.0).gap(14.0).child(heading(k, title, sub));
    if let Some(b) = folder_banner(s, k) {
        page = page.child(b);
    }
    if let Working::Updating { done, total } | Working::Checking { done, total } = s.working
        && total > 0 {
            let what = if matches!(s.working, Working::Updating { .. }) { "Updating addons" } else { "Checking GitHub" };
            let label = format!("{what}: {done} of {total}");
            page = page.child(Progress::new(Some(done as f32 / total as f32)).label(label).show_value().build(k).key("progress"));
        }
    if s.visible.is_empty() {
        return page.child(empty_state(s, k, updates_page));
    }
    let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(
        s.visible.len(),
        104.0,
        |s: &App, i| Cow::Borrowed(s.addons[s.visible[i]].key.as_str()),
        move |s: &App, i| {
            let k = crate::theme::kit(dark);
            // Rows carry their own vertical padding: virtual rows take no margins or gaps.
            row().key(s.addons[s.visible[i]].key.clone()).w_full().py(4.0).child(card(s, &s.addons[s.visible[i]], k, dark))
        },
    );
    page.child(col().key("scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(16.0).child(rows))
}

fn empty_state(s: &App, k: &Kit, updates_page: bool) -> El {
    let c = &k.c;
    let msg = if !s.loaded {
        "Looking for addons…"
    } else if updates_page {
        "Everything is up to date."
    } else if !s.search.text.trim().is_empty() {
        "No addons match your search."
    } else {
        "No addons installed yet. Link one from GitHub to install it."
    };
    col()
        .key("empty")
        .w_full()
        .grow(1.0)
        .center()
        .gap(10.0)
        .child(icon(&icons::LIBRARY, 34.0).color(c.icon_faint))
        .child(text(msg.to_owned()).font(k.ty.ui).color(c.text_muted))
}

/// Link Addon: paste a repository, then the addons that advertise one.
pub fn link_page(s: &App, k: &Kit, dark: bool) -> El {
    let c = &k.c;
    let ready = s.scan.forever_found && !s.link.text.trim().is_empty() && !s.link_working;
    let install = |s: &mut App| {
        let repo = s.link.text.trim().to_owned();
        if !repo.is_empty() && !s.link_working {
            s.link_repo(repo, None, true);
        }
    };
    let field = row()
        .key("link-card")
        .w_full()
        .gap(12.0)
        .center_y()
        .padding(16.0)
        .radius(k.radius.lg)
        .fill(c.layer_01)
        .border(1.0, c.border_muted)
        .child(icon(&icons::BRANCH, 26.0).color(crate::theme::gold(dark)))
        .child(
            col().grow(1.0).child(
                TextInput::new(&s.link)
                    .placeholder("https://github.com/owner/repository")
                    .large()
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.link)
                    .on_submit(move |s: &mut App, _: &mut Tx| install(s))
                    .build(k),
            ),
        )
        .child(
            Button::new(if s.link_working { "Installing…" } else { "Install" })
                .variant(ButtonVariant::Submit)
                .icon(&icons::DOWNLOAD)
                .disabled(!ready)
                .rolling("install-label")
                .on_press(move |s: &mut App| install(s))
                .build(k)
                .key("install"),
        );
    let mut page = col()
        .key("link-page")
        .w_full()
        .padding(24.0)
        .gap(12.0)
        .child(heading(k, "Link an Addon", "Paste a GitHub repository. We install it and keep it up to date.".into()));
    if let Some(b) = folder_banner(s, k) {
        page = page.child(b);
    }
    page = page.child(field).child(
        text("Installs into Forever from the latest GitHub release, falling back to tags or the default branch. Downloads built for other clients (Classic, Era) are skipped.".to_owned())
            .font(k.ty.small)
            .color(c.text_muted)
            .wrap(),
    );
    let suggestions: Vec<_> = s.addons.iter().filter(|a| a.status == Status::Unlinked && a.github_hint.is_some()).collect();
    if !suggestions.is_empty() {
        page = page
            .child(section(k, "Found in your installed addons"))
            .child(text("These addons advertise a GitHub page. Link them to start tracking updates.".to_owned()).font(k.ty.small).color(c.text_muted));
        for a in suggestions {
            let (repo, folder) = (a.github_hint.clone().unwrap_or_default(), a.folder.clone());
            page = page.child(
                row()
                    .key(format!("suggest-{}", a.folder))
                    .w_full()
                    .py(10.0)
                    .px(14.0)
                    .gap(12.0)
                    .center_y()
                    .justify_between()
                    .radius(k.radius.md)
                    .fill(c.layer_01)
                    .border(1.0, c.border_muted)
                    .child(
                        col()
                            .child(text(a.name.clone()).font(k.ty.ui_medium).color(c.text_base))
                            .child(text(repo.clone()).font(k.ty.small).color(c.text_muted)),
                    )
                    .child(
                        Button::new("Link")
                            .variant(ButtonVariant::Ghost)
                            .icon(&icons::LINK)
                            .on_press(move |s: &mut App| s.link_repo(repo.clone(), Some(folder.clone()), false))
                            .build(k),
                    ),
            );
        }
    }
    page.scroll(ScrollSpec { stick_bottom: false }).min_h(0.0).h_full()
}

/// Settings: the game folder, update behaviour, and how the app looks and moves.
pub fn settings_page(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let hint = if s.scan.forever_found {
        format!("Found the {FLAVOR_LABEL} client ({FLAVOR}).")
    } else {
        format!("No {FLAVOR} folder found here.")
    };
    let root_row = row()
        .key("root-card")
        .w_full()
        .gap(10.0)
        .center_y()
        .padding(14.0)
        .radius(k.radius.lg)
        .fill(c.layer_01)
        .border(1.0, c.border_muted)
        .child(icon(&glyphs::FOLDER, 22.0).color(c.icon_muted))
        .child(
            col().grow(1.0).child(
                TextInput::new(&s.root)
                    .label("World of Warcraft folder")
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.root)
                    .on_submit(|s: &mut App, _: &mut Tx| {
                        let p = s.root.text.trim().to_owned();
                        s.set_wow_root(p);
                    })
                    .build(k),
            ),
        )
        .child(
            Button::new("Browse")
                .variant(ButtonVariant::Neutral)
                .on_press_tx(|_: &mut App, tx: &mut Tx| {
                    let options = rune::FileDialogOptions { title: "Choose your World of Warcraft folder".into(), ..Default::default() };
                    tx.open_folder(options, |s: &mut App, r, _tx| {
                        if let Ok(Some(p)) = r {
                            s.set_wow_root(p.to_string_lossy().into_owned());
                        }
                    });
                })
                .build(k),
        );

    let interval_labels: Vec<&str> = INTERVALS.iter().map(|i| i.1).collect();
    let current = INTERVALS.iter().find(|i| i.0 == s.settings.check_interval_min).map(|i| i.1);
    let interval = Select::new("interval", &interval_labels)
        .current(current)
        .width(190.0)
        .label("Check interval")
        .open(s.interval_open)
        .on_toggle(|s: &mut App| s.interval_open ^= true)
        .on_close(|s: &mut App| s.interval_open = false)
        .on_choose(|s: &mut App, v: &str, _: &mut Tx| {
            if let Some(i) = INTERVALS.iter().find(|i| i.1 == v) {
                s.settings.check_interval_min = i.0;
                s.save_settings();
            }
            s.interval_open = false;
        })
        .build(k, layer);

    let token = row()
        .gap(6.0)
        .center_y()
        .child(
            TextInput::new(&s.token)
                .placeholder("ghp_…")
                .label("GitHub token")
                .secure()
                .revealed(s.token_shown)
                .width(Some(230.0))
                .on_edit(|s: &mut App| &mut s.token)
                .on_change(|s: &mut App, _: &mut Tx| {
                    s.settings.github_token = s.token.text.trim().to_owned();
                    s.save_settings();
                })
                .build(k),
        )
        .child(
            IconButton::new(if s.token_shown { &glyphs::EYE_OFF } else { &glyphs::EYE })
                .variant(IconButtonVariant::GhostMuted)
                .label(if s.token_shown { "Hide token" } else { "Show token" })
                .on_press(|s: &mut App| s.token_shown ^= true)
                .build(k),
        );

    let appearance = SegmentedControl::new(
        &["System", "Light", "Dark"],
        Some(match s.appearance {
            Appearance::Auto => 0,
            Appearance::Light => 1,
            Appearance::Dark => 2,
        }),
    )
    .label("Appearance")
    .on_pick(|s: &mut App, i: usize, tx: &mut Tx| {
        tx.color_motion(rune::tok::motion::CALM); // a theme switch crossfades on the calm spring
        s.appearance = [Appearance::Auto, Appearance::Light, Appearance::Dark][i];
    })
    .build(k);

    let speed_idx = if s.speed < 0.33 { 0 } else if s.speed > 0.66 { 2 } else { 1 };
    let speed = SegmentedControl::new(&["Slow", "Normal", "Fast"], Some(speed_idx))
        .label("Animation speed")
        .on_pick(|s: &mut App, i: usize, _: &mut Tx| s.speed = [0.1, 0.5, 0.9][i])
        .build(k);

    col()
        .key("settings-page")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(24.0)
        .gap(10.0)
        .child(heading(k, "Settings", "Game folder, update behaviour and appearance.".into()))
        .child(section(k, "World of Warcraft folder"))
        .child(root_row)
        .child(text(hint).font(k.ty.small).color(c.text_muted))
        .child(section(k, "Updates"))
        .child(setting_row(
            k,
            "Update automatically",
            "Install new versions in the background as soon as they are found.",
            Switch::new(s.settings.auto_update)
                .label("Update automatically")
                .hide_label()
                .on_toggle(|s: &mut App| {
                    s.settings.auto_update ^= true;
                    s.save_settings();
                })
                .build(k),
        ))
        .child(setting_row(k, "Check for updates", "Runs while the app is open, and once at startup.", interval))
        .child(setting_row(k, "GitHub token (optional)", "Raises the API limit from 60 to 5,000 requests per hour. Stored locally.", token))
        .child(section(k, "Appearance"))
        .child(setting_row(k, "Theme", "Follow the system, or pin light or dark.", appearance))
        .child(setting_row(k, "Animation speed", "Scales every spring in the app, to see how it moves.", speed))
        .child(setting_row(
            k,
            "Reduce motion",
            "Spatial travel snaps; fades and colour changes stay.",
            Switch::new(s.reduce_motion)
                .label("Reduce motion")
                .hide_label()
                .on_toggle(|s: &mut App| s.reduce_motion ^= true)
                .build(k),
        ))
        .scroll(ScrollSpec { stick_bottom: false })
}
