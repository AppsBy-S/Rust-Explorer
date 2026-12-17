//! Panel de vista previa (a la derecha, Alt+P): imagen, texto o código, y datos.

use std::path::PathBuf;

use egui::{FontId, Rect, RichText, ScrollArea, Sense, Ui, Vec2};
use rx_core::format::{size_human, thousands};
use rx_core::{Entry, FileKind};

use super::{Ui2, paint_icon};
use crate::icons::Icon;
use crate::preview::{PreviewData, is_visual};
use crate::thumbs::Thumbs;

/// Tamaño de la imagen de vista previa (píxeles lógicos).
const SIZE: f32 = 280.0;

/// Lo que el panel necesita del elemento con el foco.
pub struct Target<'a> {
    pub path: PathBuf,
    pub entry: &'a Entry,
    pub type_name: String,
    /// Datos leídos en segundo plano (`None` mientras llegan).
    pub data: Option<&'a PreviewData>,
}

pub fn show(ui: &mut Ui, g: &mut Ui2, thumbs: &mut Thumbs, target: Option<Target>) {
    let p = *g.palette;
    let Some(t) = target else {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| ui.label(RichText::new("Selecciona un archivo para ver una vista previa.").color(p.text_dim)));
        return;
    };
    let ppp = ui.ctx().pixels_per_point();
    let kind = t.entry.kind;
    ui.add_space(8.0);

    // --- Contenido ---
    let text = t.data.and_then(|d| d.text.as_deref());
    if let Some(text) = text {
        let height = (ui.available_height() * 0.6).max(120.0);
        egui::Frame::NONE.fill(p.panel).corner_radius(6).inner_margin(8).show(ui, |ui| {
            ScrollArea::both().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                ui.label(RichText::new(text).font(FontId::monospace(12.0)).color(p.text));
                if t.data.is_some_and(|d| d.truncated) {
                    ui.label(RichText::new("… (solo se muestra el principio)").size(11.0).color(p.text_dim));
                }
            });
        });
    } else {
        let w = ui.available_width().min(SIZE);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), w), Sense::hover());
        let area = Rect::from_center_size(rect.center(), Vec2::splat(w));
        let mut drawn = false;
        if is_visual(kind)
            && let Some(tex) = thumbs.get(t.path.clone(), (SIZE * ppp) as u32)
        {
            let size = tex.resolution_vec2();
            let s = (area.width() / size.x).min(area.height() / size.y);
            let fit = Rect::from_center_size(area.center(), size * s);
            ui.painter().image(tex.id(), fit, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
            drawn = true;
        }
        if !drawn {
            paint_icon(ui, g, Icon::Kind(kind), p.kind_color(kind), Rect::from_center_size(area.center(), Vec2::splat(96.0)));
        }
    }

    // --- Datos ---
    ui.add_space(10.0);
    ui.label(RichText::new(t.path.file_name().unwrap_or_default().to_string_lossy()).size(15.0).strong().color(p.text));
    let row = |ui: &mut Ui, k: &str, v: String| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(k).size(12.0).color(p.text_dim));
            ui.label(RichText::new(v).size(12.0).color(p.text));
        });
    };
    row(ui, "Tipo", t.type_name);
    if kind != FileKind::Folder {
        row(ui, "Tamaño", format!("{} ({} bytes)", size_human(t.entry.size), thousands(t.entry.size)));
    }
    row(ui, "Modificado", rx_win::time::format_filetime(t.entry.modified));
    if let Some(d) = t.data {
        if let Some(c) = d.created {
            let since = c.duration_since(std::time::SystemTime::UNIX_EPOCH).unwrap_or_default();
            let ft = (since.as_secs() + 11_644_473_600) * 10_000_000;
            row(ui, "Creado", rx_win::time::format_filetime(ft));
        }
        if let Some(n) = d.children {
            let more = if n >= 10_000 { " o más" } else { "" };
            row(ui, "Contiene", format!("{} elementos{more}", thousands(n as u64)));
        }
        if let Some(e) = &d.error {
            row(ui, "Error", e.clone());
        }
    }
    let path = t.path.parent().map(|d| d.display().to_string()).unwrap_or_default();
    ui.label(RichText::new(path).size(11.0).color(p.text_dim));
}
