//! Quality Turbo V8: optional, local-only decorative themes. Never changes PDF pixels or print settings.
use egui::{Color32, RichText};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViceTheme { Sunset, Neon, Coast }
impl ViceTheme {
    pub(crate) const ALL: [Self; 3] = [Self::Sunset, Self::Neon, Self::Coast];
    pub(crate) fn id(self) -> &'static str { match self { Self::Sunset => "sunset", Self::Neon => "neon", Self::Coast => "coast" } }
    pub(crate) fn from_id(id: &str) -> Option<Self> { Self::ALL.into_iter().find(|theme| theme.id() == id) }
    pub(crate) fn label(self) -> &'static str { match self { Self::Sunset => "Vice Sunset — pôr do sol", Self::Neon => "Vice Neon — noite", Self::Coast => "Vice Coast — tropical" } }
    pub(crate) fn short_label(self) -> &'static str { match self { Self::Sunset => "Vice Sunset", Self::Neon => "Vice Neon", Self::Coast => "Vice Coast" } }
    fn colors(self) -> (Color32, Color32, Color32) {
        let rgb = Color32::from_rgb;
        match self {
            Self::Sunset => (rgb(49, 27, 57), rgb(255, 145, 105), rgb(240, 103, 173)),
            Self::Neon => (rgb(22, 19, 49), rgb(239, 104, 219), rgb(100, 206, 255)),
            Self::Coast => (rgb(17, 48, 55), rgb(96, 224, 205), rgb(255, 169, 144)),
        }
    }
}

pub(crate) fn apply_palette(ui: &mut egui::Ui, theme: ViceTheme) {
    let (base, accent, secondary) = theme.colors();
    let v = &mut ui.style_mut().visuals;
    v.panel_fill = base;
    v.window_fill = base;
    v.faint_bg_color = base.gamma_multiply(1.25);
    v.extreme_bg_color = base.gamma_multiply(0.7);
    v.hyperlink_color = secondary;
    v.selection.bg_fill = accent.gamma_multiply(0.55);
    v.selection.stroke.color = Color32::WHITE;
    v.widgets.inactive.bg_fill = base.gamma_multiply(1.35);
    v.widgets.hovered.bg_fill = accent.gamma_multiply(0.45);
    v.widgets.active.bg_fill = accent.gamma_multiply(0.65);
}

/// Original tropical scenery, embedded once and cached on the GPU. UI only.
fn scenery(ctx: &egui::Context, theme: ViceTheme) -> egui::TextureHandle {
    let id = egui::Id::new(("quality-turbo-v9-scenery", theme.id()));
    if let Some(tex) = ctx.data_mut(|d| d.get_temp::<egui::TextureHandle>(id)) { return tex; }
    let bytes: &[u8] = match theme {
        ViceTheme::Sunset => include_bytes!("vice_art/sunset.rgba"),
        ViceTheme::Neon => include_bytes!("vice_art/neon.rgba"),
        ViceTheme::Coast => include_bytes!("vice_art/coast.rgba"),
    };
    let tex = ctx.load_texture(format!("vice-v9-{}", theme.id()), egui::ColorImage::from_rgba_unmultiplied([960, 320], bytes), egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

pub(crate) fn hero(ui: &mut egui::Ui, theme: ViceTheme, compact: bool) {
    let width = ui.available_width().max(0.0);
    if width < 40.0 { return; }
    let height = if compact { (width * 0.54).clamp(72.0, 150.0) } else { (width * 0.32).clamp(100.0, 280.0) };
    let tex = scenery(ui.ctx(), theme);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    // Centre crop, rather than stretch the landscape on narrow panels.
    let fraction = (width / height / 3.0).min(1.0);
    let uv = egui::Rect::from_min_max(egui::pos2((1.0-fraction)*0.5, 0.0), egui::pos2((1.0+fraction)*0.5, 1.0));
    painter.image(tex.id(), rect, uv, Color32::WHITE);
    let centre = rect.center();
    let label = if compact { 17.0 } else { 34.0 };
    let plaque = egui::Rect::from_center_size(centre, egui::vec2((width-12.0).min(if compact { 190.0 } else { 390.0 }), if compact { 52.0 } else { 88.0 }));
    painter.rect_filled(plaque, 8.0, Color32::from_black_alpha(145));
    painter.text(centre - egui::vec2(0.0, if compact { 9.0 } else { 13.0 }), egui::Align2::CENTER_CENTER, "VICE / QUALITY", egui::FontId::proportional(label), Color32::WHITE);
    painter.text(centre + egui::vec2(0.0, if compact { 12.0 } else { 20.0 }), egui::Align2::CENTER_CENTER, theme.short_label(), egui::FontId::proportional(if compact { 11.0 } else { 17.0 }), Color32::WHITE);
}

const W: usize = 240;
const H: usize = 135;

#[cfg(not(target_arch = "wasm32"))]
fn art_bytes(index: usize) -> Option<Vec<u8>> {
    let path = std::env::current_exe().ok()?.parent()?.join("ViceArt").join(format!("art{index}.rgba"));
    if std::fs::metadata(&path).ok()?.len() != (W * H * 4) as u64 { return None; }
    let bytes = std::fs::read(path).ok()?;
    (bytes.len() == W * H * 4).then_some(bytes)
}
#[cfg(target_arch = "wasm32")]
fn art_bytes(_: usize) -> Option<Vec<u8>> { None }

fn texture(ctx: &egui::Context, index: usize) -> Option<egui::TextureHandle> {
    let id = egui::Id::new(("quality-turbo-vice-art", index));
    if let Some(value) = ctx.data_mut(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) { return value; }
    let loaded = art_bytes(index).map(|bytes| {
        ctx.load_texture(format!("vice-art-{index}"), egui::ColorImage::from_rgba_unmultiplied([W, H], &bytes), egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|d| d.insert_temp(id, loaded.clone()));
    loaded
}

pub(crate) fn gallery(ui: &mut egui::Ui, theme: ViceTheme) {
    let (base, accent, secondary) = theme.colors();
    ui.add_space(8.0);
    egui::Frame::new().fill(base).inner_margin(egui::Margin::same(8)).corner_radius(6.0).show(ui, |ui| {
        hero(ui, theme, true);
        ui.label(RichText::new("Coleção Vice").size(18.0).strong().color(accent));
        ui.label(RichText::new(theme.short_label()).strong().color(secondary));
        ui.label(RichText::new("Galeria de estudo • não oficial").small().color(Color32::WHITE));
        let width = ui.available_width().min(W as f32);
        if width < 24.0 { return; }
        let mut any = false;
        for index in 1..=4 {
            if let Some(tex) = texture(ui.ctx(), index) {
                any = true;
                ui.add(egui::Image::new((tex.id(), egui::vec2(width, width * H as f32 / W as f32))));
            }
        }
        if !any {
            ui.label(RichText::new("Coloque a pasta ViceArt ao lado do executável e reinicie.").small().color(Color32::WHITE));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quality_turbo_vice_theme_ids() {
        for theme in ViceTheme::ALL { assert_eq!(ViceTheme::from_id(theme.id()), Some(theme)); }
        assert_eq!(ViceTheme::from_id("unknown"), None);
        assert_ne!(ViceTheme::Sunset.colors(), ViceTheme::Neon.colors());
        assert_ne!(ViceTheme::Neon.colors(), ViceTheme::Coast.colors());
    }
}
