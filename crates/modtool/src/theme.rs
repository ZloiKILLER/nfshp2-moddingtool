//! The window's colours, letters and sizes: dark, light or as Windows has it, with an accent.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals};
use std::cell::Cell;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub side: Color32,
    pub panel: Color32,
    pub field: Color32,
    pub fg: Color32,
    pub strong: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub button: Color32,
    pub active: Color32,
    pub select: Color32,
    pub selfg: Color32,
    pub danger: Color32,
    pub hover: Color32,
    pub navon: Color32,
    pub warnbg: Color32,
    pub warnfg: Color32,
    pub okbg: Color32,
    pub okfg: Color32,
    pub link: Color32,
    pub ok: Color32,
    pub busy: Color32,
    pub err: Color32,
    pub accent: Color32,
    /// The accent under the mouse.
    pub accent2: Color32,
    pub accentfg: Color32,
    /// The 3D views' ground.
    pub gl: [f32; 3],
}
const fn c(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
const DARK: Palette = Palette {
    dark: true, bg: c(0x1c1d21), side: c(0x16171a), panel: c(0x202226), field: c(0x17181b), fg: c(0xe6e7ea), strong: c(0xffffff),
    muted: c(0x9a9ea6), border: c(0x2c2e33), button: c(0x26282d), active: c(0x30333a), select: c(0x3a3f4b), selfg: c(0xffffff),
    danger: c(0xff9b94), hover: c(0x222429), navon: c(0x2a2c32), warnbg: c(0x3a2f17), warnfg: c(0xffcf70), okbg: c(0x1f2a1f),
    okfg: c(0x9be0a6), link: c(0x7ab4ff), ok: c(0x6ccf7f), busy: c(0xffb020), err: c(0xff6b5e), accent: c(0xffb020),
    accent2: c(0xffc24d), accentfg: c(0x111111), gl: [0.13, 0.14, 0.16],
};
const LIGHT: Palette = Palette {
    dark: false, bg: c(0xf3f3f5), side: c(0xe8e9ec), panel: c(0xffffff), field: c(0xffffff), fg: c(0x1b1c1f), strong: c(0x000000),
    muted: c(0x5c6068), border: c(0xd5d7dc), button: c(0xffffff), active: c(0xeceef2), select: c(0xd6e4ff), selfg: c(0x111111),
    danger: c(0xb3261e), hover: c(0xdfe1e5), navon: c(0xd6d8de), warnbg: c(0xfff1cc), warnfg: c(0x7a4b00), okbg: c(0xdff3e2),
    okfg: c(0x1d6b2c), link: c(0x0b57d0), ok: c(0x1e9e3a), busy: c(0xc77700), err: c(0xc42b1c), accent: c(0xffb020),
    accent2: c(0xffc24d), accentfg: c(0x111111), gl: [0.80, 0.82, 0.85],
};
/// (its key, its name, the accent, it under the mouse)
pub const ACCENTS: [(&str, &str, Color32, Color32); 6] = [
    ("amber", "Amber", c(0xffb020), c(0xffc24d)),
    ("blue", "Blue", c(0x4c9aff), c(0x7ab4ff)),
    ("green", "Green", c(0x3ccf7a), c(0x6be29a)),
    ("red", "Red", c(0xff6b5e), c(0xff938a)),
    ("purple", "Purple", c(0xb27cff), c(0xc9a2ff)),
    ("teal", "Teal", c(0x2ec4c4), c(0x62d9d9)),
];
pub const MODES: [(&str, &str); 3] = [("system", "System"), ("light", "Light"), ("dark", "Dark")];

thread_local! { static NOW: Cell<Palette> = const { Cell::new(DARK) } }
/// The colours of the window as it is drawn now.
pub fn p() -> Palette {
    NOW.get()
}

pub const BODY: f32 = 12.5;
pub const SMALL: f32 = 11.0;

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
pub fn icon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

/// Windows' own letters and icons; without them (Wine) the library's.
pub fn fonts() -> FontDefinitions {
    let mut f = FontDefinitions::default();
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let mut take = |name: &str, files: &[&str]| {
        for file in files {
            if let Ok(b) = std::fs::read(format!("{windows}\\Fonts\\{file}")) {
                f.font_data.insert(name.into(), Arc::new(FontData::from_owned(b)));
                return true;
            }
        }
        false
    };
    let have: Vec<(&str, bool)> = [("text", &["segoeui.ttf"][..]), ("semi", &["seguisb.ttf", "segoeuib.ttf"]),
        ("symbols", &["seguisym.ttf"]), ("glyphs", &["segmdl2.ttf", "SegoeIcons.ttf"]), ("mono", &["consola.ttf"])]
        .into_iter().map(|(n, files)| (n, take(n, files))).collect();
    let is = |n: &str| have.iter().any(|h| h.0 == n && h.1);
    let plain = f.families[&FontFamily::Proportional].clone();
    let list = |first: &[&str]| first.iter().filter(|n| is(n)).map(|n| n.to_string()).chain(plain.iter().cloned()).collect::<Vec<_>>();
    f.families.insert(FontFamily::Proportional, list(&["text", "symbols"]));
    f.families.insert(FontFamily::Name("semibold".into()), list(&["semi", "text", "symbols"]));
    f.families.insert(FontFamily::Name("icons".into()), list(&["glyphs", "text"]));
    let mono = f.families[&FontFamily::Monospace].clone();
    f.families.insert(FontFamily::Monospace, is("mono").then(|| "mono".to_string()).into_iter().chain(mono).collect());
    f
}

/// HKCU\...\Personalize: Windows' choice for the programs.
fn windows_is_dark() -> bool {
    crate::win::registry_number("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "AppsUseLightTheme") == Some(0)
}
/// The colours for the settings; true: they are others than before.
pub fn choose(mode: &str, accent: &str) -> bool {
    let dark = match mode {
        "light" => false,
        "dark" => true,
        _ => windows_is_dark(),
    };
    let mut new = if dark { DARK } else { LIGHT };
    let a = ACCENTS.iter().find(|a| a.0 == accent).unwrap_or(&ACCENTS[0]);
    (new.accent, new.accent2) = (a.2, a.3);
    if dark {
        new.busy = a.2;
    }
    let old = NOW.replace(new);
    old.dark != new.dark || old.accent != new.accent
}

/// The library's own widgets in these colours.
pub fn apply(ctx: &egui::Context) {
    let p = p();
    ctx.set_theme(if p.dark { egui::Theme::Dark } else { egui::Theme::Light });
    let mut v = if p.dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.bg;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.extreme_bg_color = p.field;
    v.text_edit_bg_color = Some(p.field);
    v.faint_bg_color = p.panel;
    v.hyperlink_color = p.link;
    v.warn_fg_color = p.warnfg;
    v.error_fg_color = p.err;
    v.weak_text_color = Some(p.muted);
    v.selection.bg_fill = p.select;
    v.selection.stroke = Stroke::new(1.0, p.selfg);
    v.button_frame = true;
    let w = &mut v.widgets;
    for (s, bg, line, fg) in [(&mut w.noninteractive, p.bg, p.border, p.fg), (&mut w.inactive, p.button, p.border, p.fg),
                              (&mut w.hovered, p.active, p.border, p.strong), (&mut w.active, p.active, p.accent, p.strong),
                              (&mut w.open, p.active, p.border, p.strong)] {
        s.bg_fill = bg;
        s.weak_bg_fill = bg;
        s.bg_stroke = Stroke::new(1.0, line);
        s.fg_stroke = Stroke::new(1.0, fg);
        s.corner_radius = CornerRadius::same(4);
        s.expansion = 0.0;
    }
    ctx.set_visuals_of(if p.dark { egui::Theme::Dark } else { egui::Theme::Light }, v);
    ctx.global_style_mut(|s| {
        s.text_styles = [(TextStyle::Body, font(BODY)), (TextStyle::Button, font(BODY)), (TextStyle::Small, font(SMALL)),
                         (TextStyle::Heading, bold(17.0)), (TextStyle::Monospace, FontId::monospace(BODY))].into();
        s.spacing.item_spacing = egui::vec2(8.0, 4.0);
        s.spacing.button_padding = egui::vec2(10.0, 4.0);
        s.spacing.interact_size = egui::vec2(20.0, 24.0);
        s.spacing.icon_width = 15.0;
        s.spacing.scroll = egui::style::ScrollStyle { bar_width: 9.0, bar_inner_margin: 3.0, bar_outer_margin: 0.0, ..egui::style::ScrollStyle::solid() };
        s.interaction.tooltip_delay = 0.4;
        s.interaction.selectable_labels = false;
        s.animation_time = 0.08;
    });
}
