//! The Guardian, Pantheon's mascot: a 3 s wave-and-blink loop drawn from a
//! 10 x 9 sheet of 128 px frames.

use std::time::Duration;

use eframe::egui;

const COLUMNS: usize = 10;
const ROWS: usize = 9;
const FRAMES: usize = 90;
const FPS: f64 = 30.0;

pub struct Guardian {
    sheet: egui::TextureHandle,
}

impl Guardian {
    pub fn load(ctx: &egui::Context) -> Option<Self> {
        let image = image::load_from_memory(include_bytes!("../assets/guardian-sheet.png")).ok()?.to_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        Some(Guardian { sheet: ctx.load_texture("guardian_sheet", color, egui::TextureOptions::LINEAR) })
    }

    /// Draw the current frame at `size` points square; `animate: false` holds the first frame.
    pub fn show(&self, ui: &mut egui::Ui, size: f32, animate: bool) -> egui::Response {
        let frame = if animate {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
            ((ui.input(|i| i.time) * FPS) as usize) % FRAMES
        } else {
            0
        };
        ui.add(egui::Image::new((self.sheet.id(), egui::vec2(size, size))).uv(frame_uv(frame)))
    }
}

/// The texture coordinates of `frame` in the sheet (row-major).
fn frame_uv(frame: usize) -> egui::Rect {
    let (col, row) = (frame % COLUMNS, frame / COLUMNS);
    let (w, h) = (1.0 / COLUMNS as f32, 1.0 / ROWS as f32);
    egui::Rect::from_min_size(egui::pos2(col as f32 * w, row as f32 * h), egui::vec2(w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_map_onto_the_sheet() {
        assert_eq!(frame_uv(0).min, egui::pos2(0.0, 0.0));
        let last = frame_uv(FRAMES - 1);
        assert!((last.max.x - 1.0).abs() < 1e-6 && (last.max.y - 1.0).abs() < 1e-6);
        assert!((frame_uv(10).min.y - 1.0 / ROWS as f32).abs() < 1e-6);
    }
}
