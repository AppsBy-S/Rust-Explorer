//! Comportamiento común a todas las vistas (detalles, lista e iconos): seleccionar,
//! abrir, arrastrar, soltar sobre carpetas, renombrar y el fondo de cada elemento.

use std::path::{Path, PathBuf};

use egui::{Id, Rect, Response, Stroke, Ui};

use super::{Action, DragPayload, drop_kind};
use crate::state::{RenameEdit, Tab};
use crate::theme::Palette;

/// Gestiona clics, doble clic, clic central, arrastrar y soltar de un elemento.
/// Devuelve `true` si hay archivos arrastrados encima de él (para resaltarlo).
pub fn interact(ui: &Ui, tab: &mut Tab, idx: u32, resp: &Response, dir: Option<&Path>, actions: &mut Vec<Action>) -> bool {
    let modifiers = ui.input(|i| i.modifiers);
    let entry = &tab.listing.entries[idx as usize];
    let is_dir = entry.is_dir();
    let path = dir.map(|d| d.join(&*entry.name));

    // Arrastrar: se arrastra la selección (o este elemento, si no estaba seleccionado).
    if resp.drag_started() {
        if !tab.selection.items.contains(&idx) {
            tab.selection.select_only(idx);
        }
        let paths = tab.selected_paths();
        if !paths.is_empty() {
            egui::DragAndDrop::set_payload(ui.ctx(), DragPayload(paths));
        }
    }

    // Soltar sobre una carpeta (que no sea una de las arrastradas).
    let mut drop_target = false;
    if is_dir
        && let Some(target) = &path
        && let Some(payload) = resp.dnd_hover_payload::<DragPayload>()
        && !payload.0.iter().any(|s| s == target)
    {
        drop_target = true;
        let kind = drop_kind(&payload.0, target, modifiers);
        let verb = if kind == rx_core::ops::TransferKind::Copy { "Copiar" } else { "Mover" };
        let name = target.file_name().unwrap_or_default().to_string_lossy();
        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), Id::unique("dnd-tip"), egui::PopupAnchor::Pointer)
            .show(|ui| ui.label(format!("{verb} a «{name}»")));
        if let Some(payload) = resp.dnd_release_payload::<DragPayload>() {
            actions.push(Action::Drop { sources: payload.0.clone(), dest: target.clone(), kind });
        }
    }

    if resp.clicked() {
        if modifiers.command {
            tab.selection.toggle(idx);
        } else if modifiers.shift {
            tab.selection.select_range(&tab.listing, idx);
        } else {
            tab.selection.select_only(idx);
        }
    }
    if resp.double_clicked() {
        actions.push(Action::Open(idx));
    }
    // Clic derecho: si el elemento no estaba seleccionado, se selecciona solo él.
    if resp.secondary_clicked() && !tab.selection.items.contains(&idx) {
        tab.selection.select_only(idx);
    }
    if let Some(dir) = dir {
        resp.context_menu(|ui| super::menu::item(ui, tab, idx, dir, actions));
    }
    // Clic central sobre una carpeta: abrirla en una pestaña nueva (como en el navegador).
    if resp.middle_clicked()
        && is_dir
        && let Some(p) = path
    {
        actions.push(Action::OpenInNewTab(p));
    }
    drop_target
}

/// Fondo de un elemento: seleccionado, bajo el ratón, destino de arrastre y foco.
pub fn paint_background(ui: &Ui, p: &Palette, rect: Rect, resp: &Response, selected: bool, focused: bool, drop_target: bool) {
    if drop_target {
        ui.painter().rect_filled(rect, p.radius.min(4), p.selection);
        ui.painter().rect_stroke(rect, p.radius.min(4), Stroke::new(1.5, p.accent), egui::StrokeKind::Inside);
    } else if selected {
        ui.painter().rect_filled(rect, p.radius.min(4), p.selection);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, p.radius.min(4), p.hover);
    }
    if focused && ui.memory(|m| m.focused().is_none()) {
        ui.painter().rect_stroke(rect, p.radius.min(4), Stroke::new(1.0, p.accent.gamma_multiply(0.6)), egui::StrokeKind::Inside);
    }
}

/// Si este elemento se está renombrando, dibuja el cuadro de texto en `field` y
/// devuelve `true` (la vista no debe dibujar el nombre). Al confirmar, anota la acción.
pub fn rename_in_place(ui: &mut Ui, tab: &mut Tab, idx: u32, field: Rect, dir: Option<&Path>, actions: &mut Vec<Action>) -> bool {
    let entry = &tab.listing.entries[idx as usize];
    let (is_dir, old_name) = (entry.is_dir(), entry.name.clone());
    let Some(edit) = tab.rename.as_mut().filter(|r| r.entry == idx) else { return false };
    if let Some(result) = rename_field(ui, edit, field, is_dir) {
        if let (Some(dir), Some(new_name)) = (dir, result)
            && new_name != *old_name
        {
            let path: PathBuf = dir.join(&*old_name);
            actions.push(Action::CommitRename { path, new_name });
        }
        tab.rename = None;
    }
    true
}

/// Cuadro de texto para renombrar.
///
/// Devuelve `None` mientras se edita, `Some(Some(nombre))` al confirmar (Intro o
/// clic fuera, como en Windows) y `Some(None)` al cancelar (Esc).
fn rename_field(ui: &mut Ui, edit: &mut RenameEdit, rect: Rect, is_dir: bool) -> Option<Option<String>> {
    let id = Id::unique("rename-field");
    let out = ui
        .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            egui::TextEdit::singleline(&mut edit.text).id(id).desired_width(rect.width()).margin(egui::vec2(4.0, 2.0)).show(ui)
        })
        .inner;
    if std::mem::take(&mut edit.fresh) {
        // Primer fotograma: foco y selección del nombre SIN la extensión, para
        // poder escribir el nombre nuevo sin borrar ".pdf" por accidente.
        out.response.request_focus();
        let chars = edit.text.chars().count();
        let stem = if is_dir {
            chars
        } else {
            match edit.text.rfind('.') {
                Some(dot) if dot > 0 => edit.text[..dot].chars().count(),
                _ => chars,
            }
        };
        let mut state = out.state;
        state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(stem),
        )));
        state.store(ui.ctx(), id);
        return None;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        return Some(None);
    }
    if out.response.lost_focus() {
        let name = edit.text.trim().to_string();
        return Some(if name.is_empty() { None } else { Some(name) });
    }
    None
}
