//! Tira de pestañas, encima de la barra de herramientas.

use egui::{Align2, FontId, Rect, Sense, Ui, Vec2, pos2};

use super::{Ui2, elided, icon_button, paint_icon};
use crate::icons::Icon;

pub enum TabAction {
    Select(usize),
    Close(usize),
    New,
}

/// Dibuja las pestañas. `titles` en orden; `active` es la visible.
pub fn show(ui: &mut Ui, g: &mut Ui2, titles: &[String], active: usize) -> Option<TabAction> {
    let p = *g.palette;
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        // Las pestañas se encogen si no caben, como en un navegador.
        let free = ui.available_width() - 40.0;
        let w = (free / titles.len().max(1) as f32).clamp(90.0, 220.0);
        for (i, title) in titles.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
            let is_active = i == active;
            if is_active {
                ui.painter().rect_filled(rect, p.radius, p.selection);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, p.radius, p.hover);
            }
            let icon = Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), Vec2::splat(15.0));
            paint_icon(ui, g, Icon::Kind(rx_core::FileKind::Folder), p.kind_color(rx_core::FileKind::Folder), icon);
            let galley = elided(ui, title, FontId::proportional(13.0), p.text, w - 60.0);
            let at = Align2::LEFT_CENTER.anchor_size(pos2(rect.left() + 30.0, rect.center().y), galley.size());
            ui.painter().galley(at.min, galley, p.text);

            // Botón de cerrar (solo si hay más de una pestaña).
            let close = Rect::from_center_size(pos2(rect.right() - 14.0, rect.center().y), Vec2::splat(20.0));
            let close_resp = ui.interact(close, egui::Id::unique(("tab-close", i)), Sense::click());
            if titles.len() > 1 && (resp.hovered() || close_resp.hovered() || is_active) {
                if close_resp.hovered() {
                    ui.painter().rect_filled(close, 4, p.hover);
                }
                paint_icon(ui, g, Icon::Close, p.text_dim, close.shrink(4.0));
            }
            if titles.len() > 1 && (close_resp.clicked() || resp.middle_clicked()) {
                out = Some(TabAction::Close(i));
            } else if resp.clicked() {
                out = Some(TabAction::Select(i));
            }
        }
        if icon_button(ui, g, Icon::Plus, true, "Nueva pestaña (Ctrl+T)").clicked() {
            out = Some(TabAction::New);
        }
    });
    out
}
