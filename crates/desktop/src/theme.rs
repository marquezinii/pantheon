//! Pantheon's look: the monochrome brand (charcoal surfaces, white accent).

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};

pub const BRAND: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf2);
/// Text drawn on top of a [`BRAND`] fill.
pub const ON_BRAND: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
pub const BRAND_SOFT: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x2c);
pub const BG: Color32 = Color32::from_rgb(0x0d, 0x0d, 0x0d);
pub const PANEL: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
pub const CARD: Color32 = Color32::from_rgb(0x1b, 0x1b, 0x1b);
pub const CARD_HOVER: Color32 = Color32::from_rgb(0x25, 0x25, 0x25);
pub const BORDER: Color32 = Color32::from_rgb(0x30, 0x30, 0x30);
pub const TEXT: Color32 = Color32::from_rgb(0xed, 0xed, 0xed);
pub const MUTED: Color32 = Color32::from_rgb(0x8f, 0x8f, 0x8f);
pub const OK: Color32 = Color32::from_rgb(0x4c, 0xc3, 0x8a);
pub const WARN: Color32 = Color32::from_rgb(0xe8, 0xb3, 0x4b);
pub const ERROR: Color32 = Color32::from_rgb(0xef, 0x5b, 0x5b);
pub const INFO: Color32 = Color32::from_rgb(0x5b, 0x9b, 0xef);

/// Distinct colours for team members' names.
const MEMBER_COLORS: [Color32; 8] = [
    Color32::from_rgb(0xf0, 0x7a, 0xb5),
    Color32::from_rgb(0x7a, 0xb8, 0xf0),
    Color32::from_rgb(0x8f, 0xd6, 0x9a),
    Color32::from_rgb(0xf0, 0xc0, 0x6a),
    Color32::from_rgb(0xb8, 0x9c, 0xf5),
    Color32::from_rgb(0x6a, 0xd8, 0xd0),
    Color32::from_rgb(0xf5, 0x92, 0x7a),
    Color32::from_rgb(0xc9, 0xd4, 0x6a),
];

pub fn member_color(id: &str) -> Color32 {
    let hash = id.bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    MEMBER_COLORS[(hash as usize) % MEMBER_COLORS.len()]
}

/// Use the system UI font, with symbol and emoji fonts as fallbacks, so icons
/// such as 👑 ⚙ + render. Missing fonts are skipped.
fn install_system_fonts(ctx: &egui::Context) {
    let candidates: &[(&str, &[&str], bool)] = if cfg!(windows) {
        &[
            ("system-ui", &[r"C:\Windows\Fonts\segoeui.ttf"], true),
            ("system-symbols", &[r"C:\Windows\Fonts\seguisym.ttf"], false),
            ("system-emoji", &[r"C:\Windows\Fonts\seguiemj.ttf"], false),
        ]
    } else if cfg!(target_os = "macos") {
        &[("system-symbols", &["/System/Library/Fonts/Apple Symbols.ttf"], false)]
    } else {
        &[(
            "system-symbols",
            &["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/TTF/DejaVuSans.ttf"],
            false,
        )]
    };
    let mut fonts = egui::FontDefinitions::default();
    let mut added = false;
    for (name, paths, primary) in candidates {
        let Some(bytes) = paths.iter().find_map(|path| std::fs::read(path).ok()) else { continue };
        fonts.font_data.insert((*name).to_string(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let list = fonts.families.entry(family.clone()).or_default();
            if *primary && family == FontFamily::Proportional {
                list.insert(0, (*name).to_string());
            } else {
                list.push((*name).to_string());
            }
        }
        added = true;
    }
    if added {
        ctx.set_fonts(fonts);
    }
}

pub fn apply(ctx: &egui::Context) {
    install_system_fonts(ctx);
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = PANEL;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = BG;
    visuals.faint_bg_color = CARD;
    visuals.hyperlink_color = Color32::from_rgb(0xc8, 0xc8, 0xc8);
    visuals.selection.bg_fill = Color32::from_rgb(0x3d, 0x3d, 0x3d);
    visuals.selection.stroke = Stroke::new(1.0, TEXT);
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.noninteractive.weak_bg_fill = CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.inactive.bg_fill = CARD;
    visuals.widgets.inactive.weak_bg_fill = CARD;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.hovered.bg_fill = CARD_HOVER;
    visuals.widgets.hovered.weak_bg_fill = CARD_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BRAND);
    visuals.widgets.active.bg_fill = BRAND_SOFT;
    visuals.widgets.active.weak_bg_fill = BRAND_SOFT;
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(6);
    }
    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::new(20.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(14.5, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
            (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
    });
}

/// The filled, high-contrast button for a screen's main action.
pub fn primary_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text).color(ON_BRAND)).fill(BRAND)
}

/// Decode an embedded PNG into a texture.
pub fn load_texture(ctx: &egui::Context, name: &str, png: &[u8]) -> Option<egui::TextureHandle> {
    let image = image::load_from_memory(png).ok()?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    Some(ctx.load_texture(name, color, egui::TextureOptions::LINEAR))
}

/// A small rounded label, e.g. a status or a role.
pub fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.18))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).small().color(color));
        });
}
