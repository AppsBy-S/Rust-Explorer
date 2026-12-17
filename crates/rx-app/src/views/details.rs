//! Vista de detalles **virtualizada**: nombre, fecha, tipo y tamaño.
//!
//! La clave del rendimiento está en `ScrollArea::show_rows`: le decimos cuántas
//! filas hay y su altura, y egui nos devuelve solo el rango visible (unas 30
//! filas). Con 50.000 archivos dibujamos 30, no 50.000. La barra de
//! desplazamiento se calcula con `filas × altura`, sin crear las filas.

use std::collections::HashMap;

use egui::{Align2, CursorIcon, FontId, Id, Rect, Sense, Stroke, Ui, Vec2, pos2};
use rx_core::{FileKind, SortKey, format};

use std::path::PathBuf;

use super::{Action, DragPayload, Ui2, drop_kind, elided, paint_icon};
use crate::icons::Icon;
use crate::state::{RenameEdit, Tab};
use crate::theme::ROW_HEIGHT;
use crate::workers::Workers;

/// Lo que la vista devuelve además de las acciones.
pub struct DetailsOutput {
    /// Filas dibujadas este fotograma (para el benchmark: "ya hay contenido").
    pub visible_rows: usize,
}

const PAD: f32 = 10.0;

pub fn show(
    ui: &mut Ui,
    g: &mut Ui2,
    tab: &mut Tab,
    type_names: &HashMap<Option<String>, String>,
    workers: &mut Workers,
    actions: &mut Vec<Action>,
) -> DetailsOutput {
    header(ui, g, tab);

    let n = tab.listing.order.len();
    let dir = tab.location().as_path().map(|p| p.to_path_buf());
    let p = *g.palette;

    // Fondo clicable: un clic en el hueco libre deselecciona. Las filas se
    // registran después, así que quedan "encima" y reciben sus propios clics.
    let bg = ui.interact(ui.available_rect_before_wrap(), Id::unique("details-bg"), Sense::click());
    if bg.clicked() {
        tab.selection.clear();
    }

    let mut area = egui::ScrollArea::vertical().id_salt("details").auto_shrink([false, false]);

    // Desplazar al foco tras usar el teclado: calculamos el desplazamiento a mano
    // porque la fila con el foco puede no estar dibujada (fuera de la vista).
    let state_id = Id::unique("details-scroll");
    let (offset, view_h) = ui.data(|d| d.get_temp::<(f32, f32)>(state_id)).unwrap_or((0.0, 0.0));
    if std::mem::take(&mut tab.scroll_to_focus)
        && let Some(row) = tab.selection.focus.and_then(|f| tab.listing.row_of(f))
    {
        let top = row as f32 * ROW_HEIGHT;
        if top < offset {
            area = area.vertical_scroll_offset(top);
        } else if top + ROW_HEIGHT > offset + view_h && view_h > 0.0 {
            area = area.vertical_scroll_offset(top + ROW_HEIGHT - view_h);
        }
    }

    let mut visible_rows = 0;
    let output = area.show_rows(ui, ROW_HEIGHT, n, |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let cols = &tab.columns;
        let font = FontId::proportional(14.0);
        let modifiers = ui.input(|i| i.modifiers);

        for row in range {
            visible_rows += 1;
            let idx = tab.listing.order[row];
            let entry = &tab.listing.entries[idx as usize];
            let width = ui.available_width().max(cols.name + cols.modified + cols.kind + cols.size);
            // `click_and_drag`: la misma fila sirve para hacer clic y para arrastrar.
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::click_and_drag());
            let path = dir.as_ref().map(|d| d.join(&*entry.name));

            // --- Arrastrar: lo que se arrastra es la selección (o esta fila, si no estaba seleccionada) ---
            if resp.drag_started() {
                if !tab.selection.items.contains(&idx) {
                    tab.selection.select_only(idx);
                }
                if let Some(d) = &dir {
                    let paths: Vec<PathBuf> = tab
                        .listing
                        .order
                        .iter()
                        .filter(|i| tab.selection.items.contains(i))
                        .map(|&i| d.join(&*tab.listing.entries[i as usize].name))
                        .collect();
                    egui::DragAndDrop::set_payload(ui.ctx(), DragPayload(paths));
                }
            }
            // --- Soltar sobre una carpeta (que no sea una de las arrastradas) ---
            let mut drop_target = false;
            if entry.is_dir()
                && let Some(target) = &path
                && let Some(payload) = resp.dnd_hover_payload::<DragPayload>()
                && !payload.0.iter().any(|s| s == target)
            {
                drop_target = true;
                let kind = drop_kind(&payload.0, target, modifiers);
                let verb = if kind == rx_core::ops::TransferKind::Copy { "Copiar" } else { "Mover" };
                egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), Id::unique("dnd-tip"), egui::PopupAnchor::Pointer)
                    .show(|ui| ui.label(format!("{verb} a «{}»", entry.name)));
                if let Some(payload) = resp.dnd_release_payload::<DragPayload>() {
                    actions.push(Action::Drop { sources: payload.0.clone(), dest: target.clone(), kind });
                }
            }

            // --- Interacción ---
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

            // --- Dibujo ---
            let selected = tab.selection.items.contains(&idx);
            let row_rect = rect.shrink2(Vec2::new(4.0, 1.0));
            if drop_target {
                ui.painter().rect_filled(row_rect, 4, p.selection);
                ui.painter().rect_stroke(row_rect, 4, Stroke::new(1.5, p.accent), egui::StrokeKind::Inside);
            } else if selected {
                ui.painter().rect_filled(row_rect, 4, p.selection);
            } else if resp.hovered() {
                ui.painter().rect_filled(row_rect, 4, p.hover);
            }
            if tab.selection.focus == Some(idx) && ui.memory(|m| m.focused().is_none()) {
                ui.painter().rect_stroke(row_rect, 4, Stroke::new(1.0, p.accent.gamma_multiply(0.6)), egui::StrokeKind::Inside);
            }

            let mut x = rect.left();
            // Nombre con icono
            let icon_rect = Rect::from_center_size(pos2(x + PAD + 9.0, rect.center().y), Vec2::splat(18.0));
            paint_icon(ui, g, Icon::Kind(entry.kind), p.kind_color(entry.kind), icon_rect);
            let dim = entry.is_hidden();
            let color = if dim { p.text_dim } else { p.text };
            let name_x = x + PAD + 26.0;
            match tab.rename.as_mut().filter(|r| r.entry == idx) {
                Some(edit) => {
                    let field = Rect::from_min_max(pos2(name_x - 4.0, rect.top() + 2.0), pos2(x + cols.name - 6.0, rect.bottom() - 2.0));
                    if let Some(new_name) = rename_field(ui, edit, field, entry.is_dir()) {
                        if let (Some(path), Some(new_name)) = (&path, new_name)
                            && new_name != *entry.name
                        {
                            actions.push(Action::CommitRename { path: path.clone(), new_name });
                        }
                        tab.rename = None;
                    }
                }
                None => cell(ui, rect, name_x, cols.name - PAD - 30.0, &entry.name, &font, color, false),
            }
            x += cols.name;

            // Fecha: se formatea aquí, solo para las filas visibles.
            let date = rx_win::time::format_filetime(entry.modified);
            cell(ui, rect, x + PAD, cols.modified - PAD * 2.0, &date, &font, p.text_dim, false);
            x += cols.modified;

            // Tipo: viene de una caché por extensión que rellena el hilo del shell.
            let key = if entry.kind == FileKind::Folder {
                None
            } else {
                entry.extension().map(str::to_lowercase)
            };
            let kind_text = match type_names.get(&key) {
                Some(name) => name.clone(),
                None => {
                    workers.request_type_name(key.clone());
                    match &key {
                        Some(ext) => format!("Archivo {}", ext.to_uppercase()),
                        None if entry.kind == FileKind::Folder => "Carpeta de archivos".into(),
                        None => "Archivo".into(),
                    }
                }
            };
            cell(ui, rect, x + PAD, cols.kind - PAD * 2.0, &kind_text, &font, p.text_dim, false);
            x += cols.kind;

            if !entry.is_dir() {
                let size = format::size_column(entry.size);
                cell(ui, rect, x + cols.size - PAD, cols.size - PAD * 2.0, &size, &font, p.text_dim, true);
            }
        }
    });

    ui.data_mut(|d| d.insert_temp(state_id, (output.state.clamped_offset().y, output.inner_rect.height())));
    DetailsOutput { visible_rows }
}

/// Dibuja el texto de una celda, recortado con "…" si no cabe.
#[allow(clippy::too_many_arguments)]
fn cell(ui: &Ui, row: Rect, x: f32, max_w: f32, text: &str, font: &FontId, color: egui::Color32, right: bool) {
    if max_w <= 4.0 || text.is_empty() {
        return;
    }
    let galley = elided(ui, text, font.clone(), color, max_w);
    let anchor = if right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
    let r = anchor.anchor_size(pos2(x, row.center().y), galley.size());
    ui.painter().galley(r.min, galley, color);
}

/// Cabeceras: clic para ordenar, arrastrar el borde para cambiar el ancho.
fn header(ui: &mut Ui, g: &mut Ui2, tab: &mut Tab) {
    let p = *g.palette;
    let height = 30.0;
    let total = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, height), Sense::hover());

    let specs = [
        ("Nombre", SortKey::Name),
        ("Fecha de modificación", SortKey::Modified),
        ("Tipo", SortKey::Type),
        ("Tamaño", SortKey::Size),
    ];
    let mut x = rect.left();
    for (i, (label, key)) in specs.into_iter().enumerate() {
        let width = match i {
            0 => tab.columns.name,
            1 => tab.columns.modified,
            2 => tab.columns.kind,
            _ => tab.columns.size,
        };
        let cell = Rect::from_min_size(pos2(x, rect.top()), Vec2::new(width, height));
        let resp = ui.interact(cell, Id::unique(("col", i)), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(cell.shrink(2.0), 4, p.hover);
        }
        if resp.clicked() {
            tab.toggle_sort(key);
        }
        let right = key == SortKey::Size;
        let tx = if right { cell.right() - PAD } else { cell.left() + PAD };
        let galley = elided(ui, label, FontId::proportional(13.0), p.text_dim, width - PAD * 2.0 - 10.0);
        let anchor = if right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
        let tr = anchor.anchor_size(pos2(tx, cell.center().y), galley.size());
        ui.painter().galley(tr.min, galley, p.text_dim);

        // Flecha de orden sobre la columna activa.
        if tab.sort.key == key {
            let cx = cell.center().x;
            let (a, b) = if tab.sort.descending { (-1.0, 1.0) } else { (1.0, -1.0) };
            let y = cell.top() + 5.0;
            let pts = vec![pos2(cx - 4.0, y + 2.0 * (1.0 + a)), pos2(cx + 4.0, y + 2.0 * (1.0 + a)), pos2(cx, y + 2.0 * (1.0 + b))];
            ui.painter().add(egui::Shape::convex_polygon(pts, p.text_dim, Stroke::NONE));
        }

        // Asa para redimensionar en el borde derecho de la columna.
        let handle = Rect::from_center_size(pos2(cell.right(), cell.center().y), Vec2::new(8.0, height));
        let drag = ui.interact(handle, Id::unique(("col-resize", i)), Sense::drag());
        if drag.hovered() || drag.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        ui.painter().line_segment(
            [pos2(cell.right(), cell.top() + 8.0), pos2(cell.right(), cell.bottom() - 8.0)],
            Stroke::new(1.0, p.border),
        );
        if drag.dragged() {
            let w = match i {
                0 => &mut tab.columns.name,
                1 => &mut tab.columns.modified,
                2 => &mut tab.columns.kind,
                _ => &mut tab.columns.size,
            };
            *w = (*w + drag.drag_delta().x).clamp(60.0, 1200.0);
        }
        x += width;
    }
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, p.border));
}

/// Cuadro de texto para renombrar dentro de la fila.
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
