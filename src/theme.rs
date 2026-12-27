//! The look: WoW gold on ink, built from three seed colours. rune-kit derives layers, borders,
//! hover and press states, and contrast-safe secondary text from them.

use std::sync::OnceLock;

use rune::Color;
use rune::TextStyle;
use rune::color::hex;
use rune::tok::Family;
use rune_kit::{Kit, PaletteSeed};

pub const FONTS: &[&[u8]] = &[include_bytes!("../assets/InterVariable.ttf"), include_bytes!("../assets/Cinzel.ttf")];
pub const FAMILIES: (&str, &str) = ("Inter", "Inter");

fn c(s: &str) -> Color {
    hex(s).expect("valid hex colour")
}

/// The brand gold: bright for marks on dark, deeper on light so it keeps contrast.
pub fn gold(dark: bool) -> Color {
    if dark { c("#c8aa6e") } else { c("#8a6a1f") }
}

pub fn gold_hi(dark: bool) -> Color {
    if dark { c("#f0d68a") } else { c("#6b4f10") }
}

pub fn gold_lo(dark: bool) -> Color {
    if dark { c("#7a6535") } else { c("#c9b27a") }
}

/// The kit for one appearance, built once.
pub fn kit(dark: bool) -> &'static Kit {
    static DARK: OnceLock<Kit> = OnceLock::new();
    static LIGHT: OnceLock<Kit> = OnceLock::new();
    let build = || {
        let seed = if dark {
            PaletteSeed { bg: c("#0d0f15"), fg: c("#e8e4d8"), accent: gold(true) }
        } else {
            PaletteSeed { bg: c("#f7f3e9"), fg: c("#1e1a10"), accent: gold(false) }
        };
        let mut k = Kit::from_palette(seed);
        k.c.border_focus = gold(dark);
        // Primary ("Submit") buttons and accent badges wear the brand gold.
        let ink = if dark { c("#1a1408") } else { c("#fffaf0") };
        k.c.bg_icon_button_contrast = gold(dark);
        k.c.submit_fg = ink;
        k.c.submit_icon = ink;
        k.c.bg_accent = gold(dark);
        k
    };
    if dark { DARK.get_or_init(build) } else { LIGHT.get_or_init(build) }
}

/// Cinzel, the crest lettering.
pub fn crest_font(size: f32) -> TextStyle {
    TextStyle::new(size, 600.0).family(Family::Named("Cinzel")).tracking(0.6)
}
