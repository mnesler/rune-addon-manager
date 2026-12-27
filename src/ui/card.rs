//! One addon row: icon, name and details on the left; version, status and actions on the right.

use std::f32::consts::FRAC_PI_2;

use rune::{Color, El, Tx, col, icon, row, text};
use rune_kit::{Badge, BadgeVariant, Button, ButtonVariant, IconButton, IconButtonVariant, Kit, Menu, Progress, Spinner, TextInput};

use super::parts::{icon_tile, pill};
use crate::app::{App, RowMenu};
use crate::icons;
use crate::model::{AddonView, Source, Status};
use crate::theme;
use crate::util::{ago, plural, short_date};

/// Row key used for the ⋯ trigger of an addon, so its menu can anchor to it.
pub fn more_key(a: &AddonView) -> String {
    format!("more-{}", a.folder)
}

pub fn card(s: &App, a: &AddonView, k: &Kit, dark: bool) -> El {
    let c = &k.c;
    let busy = a.link_id.is_some_and(|id| s.busy.contains(&id));
    let gold = theme::gold(dark);

    // ----- left: who it is -----
    let mut title = row().gap(8.0).center_y().child(text(a.name.clone()).font(k.ty.body_medium).color(c.text_base).truncate().shrink());
    if !a.author.is_empty() {
        title = title.child(text(format!("by {}", a.author)).font(k.ty.small).color(c.text_faint).truncate());
    }

    let mut meta = row().gap(12.0).center_y().h(18.0);
    meta = meta.child(match &a.repo {
        Some(repo) => {
            let url = format!("https://github.com/{repo}");
            row()
                .key("repo")
                .gap(4.0)
                .center_y()
                .cursor(rune::Cursor::Pointer)
                .help("Open on GitHub")
                .child(icon(&icons::BRANCH, 12.0).color(c.icon_muted))
                .child(text(repo.clone()).font(k.ty.small).color(c.text_muted))
                .on_press_tx(move |_: &mut App, tx: &mut Tx| {
                    let _ = tx.open_url(&url);
                })
        }
        None => text(a.folder.clone()).font(k.ty.small).color(c.text_faint),
    });
    let modules = a.folders.len().saturating_sub(1);
    if modules > 0 {
        meta = meta.child(text(format!("+{}", plural(modules, "module", "modules"))).font(k.ty.small).color(c.text_faint));
    }
    if a.link_id.is_some() && a.source != Source::Auto {
        meta = meta.child(Badge::new(a.source.label()).variant(BadgeVariant::Subtle).build(k));
    }
    if let Some(ms) = a.last_checked {
        meta = meta.child(text(format!("Checked {}", ago(Some(ms)))).font(k.ty.small).color(c.text_faint));
    }
    if let Some(d) = a.latest_published.as_deref().and_then(short_date) {
        meta = meta.child(text(format!("Released {d}")).font(k.ty.small).color(c.text_faint));
    }

    let mut left = col().grow(1.0).min_w(0.0).gap(3.0).child(title);
    if !a.notes.is_empty() {
        left = left.child(text(a.notes.clone()).font(k.ty.text_xsmall).color(c.text_muted).truncate());
    }
    left = left.child(meta);

    // ----- right: versions, status, actions -----
    let mut actions = row().gap(6.0).center_y();
    if busy {
        actions = actions.child(Spinner::new().size(16.0).build(k));
    }
    let id = a.link_id;
    let key = a.key.clone();
    match a.status {
        Status::Update | Status::Missing => {
            let label = if a.status == Status::Missing { "Install" } else { "Update" };
            actions = actions.child(
                Button::new(label)
                    .variant(ButtonVariant::Submit)
                    .icon(&icons::DOWNLOAD)
                    .disabled(busy)
                    .on_press(move |s: &mut App| {
                        if let Some(id) = id {
                            s.update(id)
                        }
                    })
                    .build(k)
                    .key("act"),
            );
        }
        Status::Current => {
            actions = actions.child(pill("Up to date", &c.success, Some(&icons::CHECK_CIRCLE), k).key("act"));
        }
        Status::Unchecked | Status::Error => {
            if a.status == Status::Error {
                let msg = a.error.clone().unwrap_or_else(|| "Error".into());
                let short: String = msg.chars().take(34).collect();
                actions = actions.child(pill(&short, &c.danger, Some(&icons::ALERT), k).help(msg));
            }
            actions = actions.child(
                Button::new(if a.status == Status::Error { "Retry" } else { "Check" })
                    .variant(ButtonVariant::Ghost)
                    .icon(&icons::REFRESH)
                    .disabled(busy)
                    .on_press(move |s: &mut App| {
                        if let Some(id) = id {
                            s.check(id)
                        }
                    })
                    .build(k)
                    .key("act"),
            );
        }
        Status::Unlinked => {
            let hint = a.github_hint.clone();
            let label = if hint.is_some() { "Link GitHub" } else { "Link" };
            actions = actions.child(
                Button::new(label)
                    .variant(ButtonVariant::Ghost)
                    .icon(&icons::LINK)
                    .on_press(move |s: &mut App| {
                        s.linking = (s.linking.as_deref() != Some(key.as_str())).then(|| key.clone());
                        s.link_inline.replace_text(hint.clone().unwrap_or_default());
                    })
                    .build(k)
                    .key("act"),
            );
        }
    }
    let more_key = more_key(a);
    let open_key = a.key.clone();
    let mut dummy = Vec::new();
    actions = actions.child(
        Menu::new(more_key)
            .trigger(
                IconButton::new(&icons::MORE)
                    .variant(IconButtonVariant::GhostMuted)
                    .label("More actions")
                    .on_press(move |s: &mut App| s.menu = Some(RowMenu::More(open_key.clone())))
                    .build(k),
            )
            .build(k, &mut dummy),
    );

    let mut right = col().items_end().gap(6.0);
    if a.link_id.is_some() {
        let installed = if a.installed().is_empty() { "—" } else { a.installed() };
        let mut versions = row().gap(6.0).center_y().child(text(installed.to_owned()).font(k.ty.small).color(c.text_muted));
        if a.status == Status::Update
            && let Some(latest) = &a.latest_tag {
                versions = versions
                    .child(text("→").font(k.ty.small).color(c.text_faint))
                    .child(text(latest.clone()).font(k.ty.small_medium).color(gold));
            }
        right = right.child(versions);
    } else if !a.version.is_empty() {
        right = right.child(text(a.version.clone()).font(k.ty.small).color(c.text_muted));
    }
    right = right.child(actions);

    // ----- the card -----
    let updating = a.status == Status::Update;
    let mut main = row()
        .gap(14.0)
        .center_y()
        .child(icon_tile(s, a, k, dark, 48.0))
        .child(left)
        .child(right);
    let mut card = col().w_full().padding(14.0).gap(10.0).radius(k.radius.lg).fill(c.layer_01);
    card = card.border(1.0, if updating { gold.alpha(0.45) } else { c.border_muted });
    if updating {
        card = card.linear_gradient(FRAC_PI_2, [(0.0, gold.alpha(0.10)), (0.55, Color::TRANSPARENT)]);
    }
    main = main.w_full();
    card = card.child(main);
    if s.linking.as_deref() == Some(a.key.as_str()) {
        card = card.child(inline_link(s, k));
    }
    if busy {
        card = card.child(Progress::new(None).build(k));
    }
    card.key("card")
}

/// Link the typed repository to the addon whose inline form is open.
fn submit_inline(s: &mut App) {
    let folder = s.linking.clone().and_then(|k| s.find(&k).map(|a| a.folder.clone()));
    let repo = s.link_inline.text.trim().to_owned();
    if !repo.is_empty() {
        s.link_repo(repo, folder, false);
    }
}

fn inline_link(s: &App, k: &Kit) -> El {
    let repo_ok = !s.link_inline.text.trim().is_empty();
    row()
        .key("inline-link")
        .gap(8.0)
        .center_y()
        .w_full()
        .child(
            col().grow(1.0).child(
                TextInput::new(&s.link_inline)
                    .placeholder("https://github.com/owner/repository")
                    .leading_icon(&icons::BRANCH)
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.link_inline)
                    .on_submit(|s: &mut App, _: &mut Tx| submit_inline(s))
                    .build(k),
            ),
        )
        .child(Button::new("Link").variant(ButtonVariant::Submit).icon(&icons::LINK).disabled(!repo_ok).on_press(submit_inline).build(k))
        .child(Button::new("Cancel").variant(ButtonVariant::Ghost).on_press(|s: &mut App| s.linking = None).build(k))
}
