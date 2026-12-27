//! The window: sidebar, toolbar, the current page, and the overlays above them.

mod card;
mod pages;
mod parts;

use rune::{Chrome, Cx, El, KeyEvent, Spring, Tx, col, row, text};
use rune_kit::shell::{self, PaneMotion, Sidebar, SidebarRow, SidebarToggle, SplitView, Toolbar};
use rune_kit::{Button, ButtonVariant, ControlSize, Dialog, IconButton, IconButtonVariant, Kit, Menu, MenuEntry, MenuItem, TextInput, Toast, ToastRegion};

use crate::app::{App, Appearance, Page, RowMenu, Working};
use crate::icons;
use crate::model::{FLAVOR, FLAVOR_LABEL, Source};
use crate::theme;
use crate::util::plural;

pub fn chrome() -> Chrome {
    Chrome { full_size_content: true, traffic_lights: Some((16.0, 25.0)), drag_regions: true }
}

fn speed_of(v: f32) -> f32 {
    2f32.powf(v * 2.0 - 1.0)
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let dark = match s.appearance {
        Appearance::Auto => cx.system_dark(),
        Appearance::Light => false,
        Appearance::Dark => true,
    };
    if s.reduce_motion {
        cx.reduced_motion(true);
    }
    cx.time_scale(speed_of(s.speed));
    let k = theme::kit(dark);
    let mut layer: Vec<El> = Vec::new();

    let body = match s.page {
        Page::Installed | Page::Updates => pages::list_page(s, k, dark),
        Page::Link => pages::link_page(s, k, dark),
        Page::Settings => pages::settings_page(s, k, &mut layer),
    };

    let mut toolbar = Toolbar::new();
    if matches!(s.page, Page::Installed | Page::Updates) {
        toolbar = toolbar.trailing(toolbar_actions(s, k));
    }

    row_menus(s, k, &mut layer);
    confirm_dialog(s, k, &mut layer);
    layer.push(toasts(s, k));

    let split = SplitView::new(body)
        .sidebar(&s.sidebar, |s: &mut App| &mut s.sidebar, sidebar(s, k, dark))
        .toolbar(toolbar)
        .titlebar_inset(cx.titlebar_inset())
        .frame_inset(8.0)
        .toolbar_in_panel()
        .sidebar_padding(18.0, 10.0)
        .sidebar_toggle(SidebarToggle::new().size(ControlSize::Large).past_lights(16.0).edge(18.0).gap(4.0).in_header())
        .pane_motion(PaneMotion::new().spring(Spring::new(0.3, 0.0)).scale_with_width(480.0, 0.15, 0.3).fade_tail(0.15))
        .reduced_motion(cx.is_reduced_motion())
        .build(k);
    rune_kit::root(split, layer)
}

// ----- sidebar -----

fn sidebar(s: &App, k: &Kit, dark: bool) -> El {
    let nav = |label: &'static str, icon: &'static rune::Icon, page: Page| {
        let mut r = SidebarRow::new(label).icon(icon).height(34.0).selected(s.page == page).on_select(move |s: &mut App, _: &mut Tx| s.go(page));
        if page == Page::Updates && s.updates() > 0 {
            r = r.badge(s.updates().to_string());
        }
        r.build(k).key(format!("nav-{label}"))
    };
    let brand = row()
        .key("brand")
        .gap(12.0)
        .center_y()
        .py(6.0)
        .child(parts::crest(dark, 40.0))
        .child(
            col()
                .gap(1.0)
                .child(text("WoW Forever".to_owned()).font(theme::crest_font(15.0)).color(theme::gold_hi(dark)))
                .child(text("Addon Manager".to_owned()).font(k.ty.small).color(k.c.text_muted)),
        );
    let installed = s.scan.forever_found;
    let game = col()
        .key("game")
        .gap(2.0)
        .padding(12.0)
        .radius(k.radius.md)
        .fill(k.c.layer_01)
        .border(1.0, if installed { theme::gold_lo(dark).alpha(0.5) } else { k.c.border_muted })
        .child(text("GAME VERSION".to_owned()).font(k.ty.small_medium).color(k.c.text_faint))
        .child(text(FLAVOR_LABEL.to_owned()).font(theme::crest_font(14.0)).color(theme::gold(dark)))
        .child(
            text(if installed {
                plural(s.addons.len(), "addon", "addons")
            } else {
                "Not found in your WoW folder".to_owned()
            })
            .font(k.ty.small)
            .color(k.c.text_muted),
        );
    let root = s.settings.wow_root.clone();
    let folder = Button::new("Open AddOns folder")
        .variant(ButtonVariant::Ghost)
        .icon(&rune_kit::glyphs::FOLDER)
        .disabled(!installed)
        .on_press(move |_: &mut App| {
            let _ = std::process::Command::new("explorer").arg(crate::wow::addons_dir(&root)).spawn();
        })
        .build(k)
        .key("open-folder");
    Sidebar::new()
        .label("Navigation")
        .inset(0.0)
        .header_gap(4.0)
        .header_padding(0.0, 16.0)
        .row_gap(4.0)
        .header(brand)
        .child(nav("Installed", &icons::LIBRARY, Page::Installed))
        .child(nav("Updates", &icons::DOWNLOAD, Page::Updates))
        .child(nav("Link Addon", &icons::LINK, Page::Link))
        .child(nav("Settings", &icons::SLIDERS, Page::Settings))
        .footer(col().gap(8.0).child(game).child(folder))
        .build(k)
}

// ----- toolbar -----

fn toolbar_actions(s: &App, k: &Kit) -> El {
    let idle = s.working == Working::Idle;
    let check_label = match s.working {
        Working::Checking { done, total } if total > 0 => format!("Checking {done}/{total}"),
        Working::Checking { .. } => "Checking…".to_owned(),
        _ => "Check".to_owned(),
    };
    let update_label = match s.working {
        Working::Updating { done, total } => format!("Updating {done}/{total}"),
        _ if s.updates() > 0 => format!("Update All ({})", s.updates()),
        _ => "Update All".to_owned(),
    };
    let search = TextInput::new(&s.search)
        .placeholder("Search addons…")
        .leading_icon(&icons::SEARCH)
        .clear_button()
        .width(Some(220.0))
        .label("Search addons")
        .on_edit(|s: &mut App| &mut s.search)
        .on_change(|s: &mut App, _: &mut Tx| s.rebuild_filter())
        .build(k);
    row()
        .gap(8.0)
        .center_y()
        .child(search)
        .child(
            Button::new(check_label)
                .variant(ButtonVariant::Neutral)
                .icon(&icons::REFRESH)
                .rolling("check-label")
                .disabled(!idle)
                .on_press(|s: &mut App| s.check_all())
                .build(k)
                .key("check"),
        )
        .child(
            Button::new(update_label)
                .variant(ButtonVariant::Submit)
                .icon(&icons::DOWNLOAD)
                .rolling("update-label")
                .disabled(s.updates() == 0 || !idle)
                .on_press(|s: &mut App| s.update_all())
                .build(k)
                .key("update-all"),
        )
}

// ----- overlays -----

/// The open ⋯ menu of an addon row. The row holds the closed trigger; this builds the surface at
/// the root and anchors it to that trigger by key.
fn row_menus(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(open) = &s.menu else { return };
    let (RowMenu::More(key) | RowMenu::Source(key)) = open;
    let Some(a) = s.find(key) else { return };
    let source_open = matches!(open, RowMenu::Source(_));
    let (link_id, folders_key) = (a.link_id, a.key.clone());
    let mut menu = Menu::new(card::more_key(a)).standard().min_width(190.0).on_close(|s: &mut App| s.menu = None).open(true);
    if let Some(repo) = &a.repo {
        let url = format!("https://github.com/{repo}");
        menu = menu.item(MenuItem::new("Open on GitHub").icon(&icons::EXTERNAL).on_select_tx(move |s: &mut App, tx: &mut Tx| {
            let _ = tx.open_url(&url);
            s.menu = None;
        }));
    }
    let folder = crate::wow::addons_dir(&s.settings.wow_root).join(&a.folder);
    menu = menu.item(MenuItem::new("Show in folder").icon(&rune_kit::glyphs::FOLDER).on_select(move |s: &mut App| {
        let _ = std::process::Command::new("explorer").arg(&folder).spawn();
        s.menu = None;
    }));
    if let Some(id) = link_id {
        let entries = Source::ALL
            .iter()
            .map(|&src| {
                MenuEntry::item(MenuItem::new(src.label()).checked(a.source == src).on_select(move |s: &mut App| {
                    s.menu = None;
                    s.set_source(id, src);
                }))
            })
            .collect();
        let open_key = folders_key.clone();
        menu = menu
            .separator()
            .group_label("Update source")
            .item(MenuItem::new(format!("Source: {}", a.source.label())).submenu(entries, source_open).on_select(move |s: &mut App| {
                s.menu = Some(RowMenu::Source(open_key.clone()));
            }))
            .item(MenuItem::new("Check now").icon(&icons::REFRESH).on_select(move |s: &mut App| {
                s.menu = None;
                s.check(id);
            }))
            .item(MenuItem::new("Unlink (keep files)").icon(&icons::UNLINK).on_select(move |s: &mut App| {
                s.menu = None;
                s.unlink(id);
            }));
    }
    let confirm_key = folders_key;
    menu = menu.separator().item(MenuItem::new("Uninstall…").icon(&icons::TRASH).danger(true).on_select(move |s: &mut App| {
        s.menu = None;
        s.confirm = Some(confirm_key.clone());
    }));
    let _ = menu.build(k, layer);
}

fn confirm_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(a) = s.confirm.as_deref().and_then(|key| s.find(key)) else { return };
    let key = a.key.clone();
    let body = row()
        .w_full()
        .gap(8.0)
        .px(16.0)
        .py(10.0)
        .justify_end()
        .child(Button::new("Cancel").variant(ButtonVariant::Ghost).on_press(|s: &mut App| s.confirm = None).build(k))
        .child(
            Button::new("Delete from disk")
                .variant(ButtonVariant::Danger)
                .icon(&icons::TRASH)
                .on_press(move |s: &mut App| {
                    s.confirm = None;
                    s.uninstall(&key);
                })
                .build(k),
        );
    Dialog::new("confirm-uninstall", format!("Delete {}?", a.name))
        .open(true)
        .description(format!("This removes: {}.", a.folders.join(", ")))
        .child(body)
        .width(420.0)
        .fit()
        .on_close(|s: &mut App| s.confirm = None)
        .build(k, layer);
}

fn toasts(s: &App, k: &Kit) -> El {
    let mut region = ToastRegion::new();
    for t in &s.toasts {
        let id = t.id;
        region = region.toast(
            Toast::new(format!("toast-{id}"), t.message.clone())
                .icon(k, if t.ok { &icons::CHECK_CIRCLE } else { &icons::ALERT })
                .closable()
                .on_close(move |s: &mut App| s.dismiss_toast(id))
                .build(k),
        );
    }
    region.build(k)
}

// ----- keys -----

pub fn on_key(s: &mut App, ev: &KeyEvent, _: &mut Tx) -> bool {
    if shell::is_sidebar_toggle(ev) {
        s.sidebar.toggle();
        return true;
    }
    let _ = (IconButton::new(&icons::MORE), IconButtonVariant::Ghost, FLAVOR);
    false
}
