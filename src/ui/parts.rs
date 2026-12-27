//! Small shared pieces: status pills, the crest, addon icon tiles, setting rows.

use rune::{Color, El, Icon, col, el, icon, row, text};
use rune_kit::{Kit, StateColors};

use crate::app::{App, IconSlot};
use crate::model::AddonView;
use crate::theme;

/// A rounded status chip: icon and label in a state's colours.
pub fn pill(label: &str, st: &StateColors, glyph: Option<&'static Icon>, k: &Kit) -> El {
    let mut r = row().center_y().gap(4.0).h(20.0).px(7.0).max_w(230.0).radius(10.0).fill(st.bg).border(1.0, st.border);
    if let Some(g) = glyph {
        r = r.child(icon(g, 12.0).color(st.fg));
    }
    r.child(text(label.to_owned()).font(k.ty.small_medium).color(st.fg).truncate())
}

/// The sidebar crest: a gold-rimmed medallion with crossed swords.
pub fn crest(dark: bool, size: f32) -> El {
    let (hi, mid, lo) = (theme::gold_hi(dark), theme::gold(dark), theme::gold_lo(dark));
    let ink = if dark { Color::BLACK.alpha(0.0) } else { Color::WHITE.alpha(0.0) };
    let _ = ink;
    let face = if dark { rune::oklch(0.24, 0.02, 85.0) } else { rune::oklch(0.93, 0.03, 85.0) };
    el().key("crest")
        .size(size, size)
        .radius(size / 2.0)
        .fill(face)
        .radial_gradient([0.3, 0.25], size, [(0.0, hi.alpha(0.28)), (0.7, mid.alpha(0.06)), (1.0, Color::TRANSPARENT)])
        .border(1.0, mid)
        .shadow(2.0, 10.0, mid.alpha(0.25))
        .child(
            el().absolute(3.0, 3.0)
                .size(size - 6.0, size - 6.0)
                .radius((size - 6.0) / 2.0)
                .border(1.0, lo)
                .center()
                .child(icon(&crate::icons::SWORDS, size * 0.5).color(hi)),
        )
}

/// The addon's icon at `size`: the WoW icon once it has loaded, else a gold monogram tile.
pub fn icon_tile(s: &App, a: &AddonView, k: &Kit, dark: bool, size: f32) -> El {
    let radius = size * 0.22;
    let rim = theme::gold_lo(dark);
    if let Some(IconSlot::Ready(img)) = s.icons.get(&a.folder) {
        return el().key("icon").size(size, size).radius(radius).border(1.5, rim).pixels(img.pixels()).shadow(1.0, 4.0, Color::BLACK.alpha(0.3));
    }
    let letter: String = a.name.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().collect();
    let loading = matches!(s.icons.get(&a.folder), Some(IconSlot::Loading));
    el().key("icon")
        .size(size, size)
        .radius(radius)
        .center()
        .fill(k.c.layer_02)
        .gradient(theme::gold(dark).alpha(if loading { 0.08 } else { 0.22 }), theme::gold_lo(dark).alpha(0.05))
        .border(1.0, rim.alpha(0.7))
        .child(text(letter).font(theme::crest_font(size * 0.42)).color(theme::gold_hi(dark)))
}

/// A page heading with a one-line subtitle under it.
pub fn heading(k: &Kit, title: &str, sub: String) -> El {
    col()
        .gap(2.0)
        .child(text(title.to_owned()).font(theme::crest_font(21.0)).color(k.c.text_base))
        .child(text(sub).font(k.ty.small).color(k.c.text_muted))
}

/// A section label inside a page.
pub fn section(k: &Kit, label: &str) -> El {
    text(label.to_owned()).font(k.ty.small_medium).color(k.c.text_faint).mt(8.0)
}

/// One setting: title and explanation on the left, its control on the right.
pub fn setting_row(k: &Kit, title: &str, desc: &str, control: El) -> El {
    let c = &k.c;
    row()
        .w_full()
        .py(12.0)
        .px(16.0)
        .gap(16.0)
        .radius(k.radius.md)
        .fill(c.layer_01)
        .border(1.0, c.border_muted)
        .center_y()
        .justify_between()
        .child(
            col()
                .gap(2.0)
                .grow(1.0)
                .min_w(0.0)
                .child(text(title.to_owned()).font(k.ty.ui_medium).color(c.text_base))
                .child(text(desc.to_owned()).font(k.ty.small).color(c.text_muted).wrap()),
        )
        .child(control)
}

/// A full-width notice with a status colour.
pub fn banner(k: &Kit, st: &StateColors, glyph: &'static Icon, message: String, action: Option<El>) -> El {
    let mut r = row()
        .w_full()
        .center_y()
        .gap(10.0)
        .py(10.0)
        .px(14.0)
        .radius(k.radius.md)
        .fill(st.bg)
        .border(1.0, st.border)
        .child(icon(glyph, 16.0).color(st.fg))
        .child(text(message).font(k.ty.ui).color(st.fg).grow(1.0).wrap());
    if let Some(a) = action {
        r = r.child(a);
    }
    r
}
