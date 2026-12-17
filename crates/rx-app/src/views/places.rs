//! Las dos páginas "virtuales": Inicio (accesos rápidos) y Este equipo (unidades).

use std::path::PathBuf;

use egui::{Align2, FontId, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2};
use rx_core::FileKind;
use rx_core::format::size_human;
use rx_core::nav::Location;
use rx_win::{DriveInfo, KnownFolder};

use super::{Action, Ui2, elided, paint_icon};
use crate::icons::Icon;

pub fn home(ui: &mut Ui, g: &mut Ui2, quick: &[(KnownFolder, PathBuf)], drives: &[DriveInfo], actions: &mut Vec<Action>) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(12.0);
        title(ui, g, "Acceso rápido");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(8.0);
            for (kf, path) in quick {
                let color = g.palette.kind_color(FileKind::Folder);
                if card(ui, g, Icon::Kind(FileKind::Folder), color, kf.label(), &path.display().to_string(), None).double_clicked() {
                    actions.push(Action::Navigate(Location::Path(path.clone())));
                }
            }
        });
        ui.add_space(20.0);
        drives_section(ui, g, drives, actions);
    });
}

pub fn this_pc(ui: &mut Ui, g: &mut Ui2, drives: &[DriveInfo], actions: &mut Vec<Action>) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(12.0);
        drives_section(ui, g, drives, actions);
    });
}

fn drives_section(ui: &mut Ui, g: &mut Ui2, drives: &[DriveInfo], actions: &mut Vec<Action>) {
    title(ui, g, "Dispositivos y unidades");
    if drives.is_empty() {
        ui.label(egui::RichText::new("Buscando unidades…").color(g.palette.text_dim));
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        for d in drives {
            let usage = match (d.total_bytes, d.free_bytes) {
                (Some(t), Some(f)) if t > 0 => Some((1.0 - f as f32 / t as f32, format!("{} disponibles de {}", size_human(f), size_human(t)))),
                _ => None,
            };
            let subtitle = usage.as_ref().map(|u| u.1.clone()).unwrap_or_default();
            if card(ui, g, Icon::Drive, g.palette.accent, &d.display_name(), &subtitle, usage.map(|u| u.0)).double_clicked() {
                actions.push(Action::Navigate(Location::Path(d.root.clone())));
            }
        }
    });
}

fn title(ui: &mut Ui, g: &Ui2, text: &str) {
    ui.label(egui::RichText::new(text).size(16.0).strong().color(g.palette.text));
    ui.add_space(6.0);
}

/// Tarjeta con icono, título, subtítulo y, opcionalmente, barra de uso (0..1).
fn card(ui: &mut Ui, g: &mut Ui2, icon: Icon, color: egui::Color32, title: &str, subtitle: &str, usage: Option<f32>) -> egui::Response {
    let p = *g.palette;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(260.0, 64.0), Sense::click());
    let fill = if resp.hovered() { p.hover } else { p.panel };
    ui.painter().rect_filled(rect, p.radius.saturating_add(2), fill);
    ui.painter().rect_stroke(rect, p.radius.saturating_add(2), Stroke::new(1.0, p.border), StrokeKind::Inside);
    paint_icon(ui, g, icon, color, Rect::from_center_size(pos2(rect.left() + 30.0, rect.center().y), Vec2::splat(32.0)));

    let x = rect.left() + 56.0;
    let w = rect.right() - x - 10.0;
    let t = elided(ui, title, FontId::proportional(14.0), p.text, w);
    ui.painter().galley(pos2(x, rect.top() + 10.0), t, p.text);
    if let Some(u) = usage {
        let bar = Rect::from_min_size(pos2(x, rect.top() + 32.0), Vec2::new(w, 5.0));
        ui.painter().rect_filled(bar, 3, p.border);
        let mut fill_rect = bar;
        fill_rect.set_width(bar.width() * u.clamp(0.0, 1.0));
        let c = if u > 0.9 { egui::Color32::from_rgb(0xe8, 0x5a, 0x5a) } else { p.accent };
        ui.painter().rect_filled(fill_rect, 3, c);
    }
    let s = elided(ui, subtitle, FontId::proportional(12.0), p.text_dim, w);
    let y = if usage.is_some() { rect.top() + 42.0 } else { rect.top() + 32.0 };
    let r = Align2::LEFT_TOP.anchor_size(pos2(x, y), s.size());
    ui.painter().galley(r.min, s, p.text_dim);
    resp.on_hover_text("Doble clic para abrir")
}
