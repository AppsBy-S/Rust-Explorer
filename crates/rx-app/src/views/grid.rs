//! Vistas en cuadrícula: **iconos grandes** (con miniaturas) y **lista** (iconos
//! pequeños en varias columnas).
//!
//! También virtualizadas: la cuadrícula se trata como filas de `cols` elementos y
//! `show_rows` solo nos da las filas visibles.
//!
//! Nota: en el Explorador, la vista "Lista" rellena columna a columna con
//! desplazamiento horizontal. Aquí rellena fila a fila con desplazamiento vertical,
//! que es más simple de virtualizar y se lee igual de rápido. Está en el ROADMAP.

use std::path::Path;

use egui::{Align2, FontId, Id, Rect, Sense, Ui, Vec2, pos2};
use rx_core::FileKind;

use super::{Action, Ui2, elided, items, paint_icon};
use crate::icons::Icon;
use crate::state::{Tab, ViewMode};
use crate::thumbs::Thumbs;

/// Tamaño de las miniaturas en la vista de iconos (píxeles lógicos).
pub const THUMB: f32 = 96.0;

/// `one_column`: lista de una sola columna a todo lo ancho (columna central de la
/// distribución "columnas").
pub fn show(ui: &mut Ui, g: &mut Ui2, tab: &mut Tab, thumbs: &mut Thumbs, one_column: bool, actions: &mut Vec<Action>) -> usize {
    let icons = !one_column && tab.view == ViewMode::Icons;
    let width = ui.available_width();
    let cell = if icons {
        Vec2::new(124.0, 142.0)
    } else if one_column {
        Vec2::new(width, g.palette.row_height)
    } else {
        Vec2::new(260.0, g.palette.row_height)
    };
    let cols = ((width / cell.x).floor() as usize).max(1);
    tab.grid_cols = cols;
    let n = tab.listing.order.len();
    let rows = n.div_ceil(cols);
    let dir = tab.location().dir().map(Path::to_path_buf);
    let p = *g.palette;
    let ppp = ui.ctx().pixels_per_point();

    let bg = ui.interact(ui.available_rect_before_wrap(), Id::unique("grid-bg"), Sense::click());
    if bg.clicked() {
        tab.selection.clear();
    }
    if let Some(d) = tab.location().as_path().map(Path::to_path_buf) {
        let show_hidden = g.show_hidden;
        bg.context_menu(|ui| super::menu::background(ui, tab, &d, show_hidden, actions));
    }

    let mut area = egui::ScrollArea::vertical().id_salt(("grid", icons)).auto_shrink([false, false]);
    let state_id = Id::unique(("grid-scroll", icons));
    let (offset, view_h) = ui.data(|d| d.get_temp::<(f32, f32)>(state_id)).unwrap_or((0.0, 0.0));
    if std::mem::take(&mut tab.scroll_to_focus)
        && let Some(pos) = tab.selection.focus.and_then(|f| tab.listing.row_of(f))
    {
        let top = (pos / cols) as f32 * cell.y;
        if top < offset {
            area = area.vertical_scroll_offset(top);
        } else if top + cell.y > offset + view_h && view_h > 0.0 {
            area = area.vertical_scroll_offset(top + cell.y - view_h);
        }
    }

    let mut visible = 0;
    let output = area.show_rows(ui, cell.y, rows, |ui, range| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for row in range {
            let (row_rect, _) = ui.allocate_exact_size(Vec2::new(width, cell.y), Sense::hover());
            for c in 0..cols {
                let pos = row * cols + c;
                if pos >= n {
                    break;
                }
                visible += 1;
                let idx = tab.listing.order[pos];
                let rect = Rect::from_min_size(row_rect.min + Vec2::new(c as f32 * cell.x, 0.0), cell).shrink(3.0);
                let resp = ui.interact(rect, Id::unique(("item", idx)), Sense::click_and_drag());
                let drop_target = items::interact(ui, tab, idx, &resp, dir.as_deref(), actions);
                let selected = tab.selection.items.contains(&idx);
                items::paint_background(ui, &p, rect, &resp, selected, tab.selection.focus == Some(idx), drop_target);

                let entry = &tab.listing.entries[idx as usize];
                let (kind, name, hidden) = (entry.kind, entry.name.clone(), entry.is_hidden());
                let color = if hidden { p.text_dim } else { p.text };
                if icons {
                    // Miniatura (si el tipo la tiene y ya está lista) o nuestro icono.
                    let pic = Rect::from_center_size(pos2(rect.center().x, rect.top() + 8.0 + THUMB / 2.0), Vec2::splat(THUMB));
                    let mut drawn = false;
                    if crate::preview::is_visual(kind)
                        && let Some(d) = &dir
                        && let Some(tex) = thumbs.get(d.join(&*name), (THUMB * ppp) as u32)
                    {
                        let fit = fit_inside(tex.resolution_vec2(), pic);
                        ui.painter().image(tex.id(), fit, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
                        drawn = true;
                    }
                    if !drawn {
                        let size = if kind == FileKind::Folder { 72.0 } else { 60.0 };
                        paint_icon(ui, g, Icon::Kind(kind), p.kind_color(kind), Rect::from_center_size(pic.center(), Vec2::splat(size)));
                    }
                    let label = Rect::from_min_max(pos2(rect.left() + 4.0, pic.bottom() + 4.0), pos2(rect.right() - 4.0, rect.bottom() - 2.0));
                    if !items::rename_in_place(ui, tab, idx, Rect::from_min_size(label.min, Vec2::new(label.width(), 24.0)), dir.as_deref(), actions) {
                        two_lines(ui, &name, label, color);
                    }
                } else {
                    let icon_rect = Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), Vec2::splat(18.0));
                    paint_icon(ui, g, Icon::Kind(kind), p.kind_color(kind), icon_rect);
                    let field = Rect::from_min_max(pos2(rect.left() + 28.0, rect.top() + 1.0), pos2(rect.right() - 4.0, rect.bottom() - 1.0));
                    if !items::rename_in_place(ui, tab, idx, field, dir.as_deref(), actions) {
                        let galley = elided(ui, &name, FontId::proportional(14.0), color, field.width() - 6.0);
                        let at = Align2::LEFT_CENTER.anchor_size(pos2(field.left() + 4.0, field.center().y), galley.size());
                        ui.painter().galley(at.min, galley, color);
                    }
                }
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(state_id, (output.state.clamped_offset().y, output.inner_rect.height())));
    visible
}

/// Rectángulo con la proporción de la imagen, centrado dentro de `area`.
fn fit_inside(size: Vec2, area: Rect) -> Rect {
    let s = (area.width() / size.x).min(area.height() / size.y);
    let s = if s.is_finite() { s } else { 1.0 };
    Rect::from_center_size(area.center(), size * s)
}

/// Nombre centrado en hasta dos líneas, con "…" si no cabe (como el Explorador).
fn two_lines(ui: &Ui, text: &str, rect: Rect, color: egui::Color32) {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), FontId::proportional(13.0), color, rect.width());
    job.halign = egui::Align::Center;
    job.wrap.max_rows = 2;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(pos2(rect.center().x, rect.top()), galley, color);
}
