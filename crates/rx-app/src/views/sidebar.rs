//! Panel lateral: Inicio, Acceso rápido, Este equipo y unidades.

use std::path::PathBuf;

use egui::{Align2, Color32, FontId, Rect, Sense, Ui, Vec2};
use rx_core::FileKind;
use rx_core::nav::Location;
use rx_win::{DriveInfo, KnownFolder};

use super::{Action, DragPayload, Ui2, drop_kind, paint_icon};
use crate::icons::Icon;

pub fn show(
    ui: &mut Ui,
    g: &mut Ui2,
    current: &Location,
    quick: &[(KnownFolder, PathBuf)],
    drives: &[DriveInfo],
    actions: &mut Vec<Action>,
) {
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.add_space(6.0);

    let accent = g.palette.accent;
    let folder = g.palette.kind_color(FileKind::Folder);

    if item(ui, g, Icon::Home, accent, "Inicio", *current == Location::Home).clicked() {
        actions.push(Action::Navigate(Location::Home));
    }
    section(ui, g, "Acceso rápido");
    for (kf, path) in quick {
        let selected = current.as_path() == Some(path.as_path());
        let resp = item(ui, g, Icon::Kind(FileKind::Folder), quick_color(*kf, folder), kf.label(), selected);
        drop_target(ui, g, &resp, path, actions);
        if resp.clicked() {
            actions.push(Action::Navigate(Location::Path(path.clone())));
        }
    }
    section(ui, g, "");
    if item(ui, g, Icon::Pc, accent, "Este equipo", *current == Location::ThisPc).clicked() {
        actions.push(Action::Navigate(Location::ThisPc));
    }
    for d in drives {
        let selected = current.as_path() == Some(d.root.as_path());
        let resp = item(ui, g, Icon::Drive, g.palette.text_dim, &d.display_name(), selected);
        drop_target(ui, g, &resp, &d.root, actions);
        if resp.clicked() {
            actions.push(Action::Navigate(Location::Path(d.root.clone())));
        }
    }
}

/// Un color propio por carpeta de acceso rápido ayuda a reconocerlas de un vistazo.
fn quick_color(kf: KnownFolder, folder: Color32) -> Color32 {
    match kf {
        KnownFolder::Desktop => Color32::from_rgb(0x4c, 0xc2, 0xff),
        KnownFolder::Downloads => Color32::from_rgb(0x3d, 0xdc, 0x97),
        KnownFolder::Documents => Color32::from_rgb(0x6f, 0xa8, 0xff),
        KnownFolder::Pictures => Color32::from_rgb(0xff, 0x7a, 0xb6),
        KnownFolder::Music => Color32::from_rgb(0xff, 0x8a, 0x5b),
        KnownFolder::Videos => Color32::from_rgb(0xb4, 0x8c, 0xff),
        KnownFolder::Profile => folder,
    }
}

fn section(ui: &mut Ui, g: &Ui2, title: &str) {
    ui.add_space(8.0);
    if !title.is_empty() {
        ui.label(egui::RichText::new(title).size(12.0).color(g.palette.text_dim));
        ui.add_space(2.0);
    } else {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(rect.shrink2(Vec2::new(8.0, 0.0)), 0, g.palette.border);
        ui.add_space(6.0);
    }
}

fn item(ui: &mut Ui, g: &mut Ui2, icon: Icon, color: Color32, label: &str, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = g.palette;
        if selected {
            ui.painter().rect_filled(rect, p.radius, p.selection);
            // Indicador vertical a la izquierda, como en Windows 11.
            let bar = Rect::from_min_size(rect.left_center() - Vec2::new(0.0, 8.0), Vec2::new(3.0, 16.0));
            ui.painter().rect_filled(bar, 2, p.accent);
        } else if response.hovered() {
            ui.painter().rect_filled(rect, p.radius, p.hover);
        }
        let icon_rect = Rect::from_center_size(rect.left_center() + Vec2::new(20.0, 0.0), Vec2::splat(18.0));
        paint_icon(ui, g, icon, color, icon_rect);
        let galley = super::elided(ui, label, FontId::proportional(14.0), p.text, rect.width() - 44.0);
        let pos = Align2::LEFT_CENTER.anchor_size(rect.left_center() + Vec2::new(38.0, 0.0), galley.size());
        ui.painter().galley(pos.min, galley, p.text);
    }
    response
}

/// Las carpetas y unidades del panel aceptan archivos arrastrados desde la lista.
fn drop_target(ui: &Ui, g: &Ui2, resp: &egui::Response, dest: &std::path::Path, actions: &mut Vec<Action>) {
    let Some(payload) = resp.dnd_hover_payload::<DragPayload>() else { return };
    let kind = drop_kind(&payload.0, dest, ui.input(|i| i.modifiers));
    ui.painter().rect_stroke(resp.rect, g.palette.radius, egui::Stroke::new(1.5, g.palette.accent), egui::StrokeKind::Inside);
    if let Some(payload) = resp.dnd_release_payload::<DragPayload>() {
        actions.push(Action::Drop { sources: payload.0.clone(), dest: dest.to_path_buf(), kind });
    }
}
