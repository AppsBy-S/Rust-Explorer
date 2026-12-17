//! Distribución **columnas** (columnas de Miller, como el Finder de macOS):
//!
//! ```text
//! | carpeta superior | carpeta actual        | contenido de lo seleccionado |
//! |   (resaltada la  |  (la lista de siempre: |  (otra carpeta, o la vista   |
//! |    actual)       |   selección, F2, etc.) |   previa si es un archivo)   |
//! ```
//!
//! La columna central es la pestaña normal; las laterales son listados aparte
//! (`Miller`) que la app carga en segundo plano igual que cualquier carpeta.

use std::path::PathBuf;

use egui::{Align2, FontId, Id, Rect, Sense, Ui, UiBuilder, Vec2, pos2};

use super::{Action, Ui2, elided, paint_icon};
use crate::icons::Icon;
use crate::state::Listing;

/// Una columna lateral: una carpeta y su listado.
pub struct Column {
    pub path: PathBuf,
    pub listing: Listing,
}

/// Listados de las columnas laterales.
#[derive(Default)]
pub struct Miller {
    pub parent: Option<Column>,
    pub child: Option<Column>,
}

impl Miller {
    /// El listado (de una columna lateral) al que pertenece una generación.
    pub fn listing_mut(&mut self, generation: u64) -> Option<&mut Listing> {
        [self.parent.as_mut(), self.child.as_mut()]
            .into_iter()
            .flatten()
            .map(|c| &mut c.listing)
            .find(|l| l.generation == generation && generation != 0)
    }
}

/// Reparte el ancho en tres columnas (25 % | 40 % | 35 %) separadas por una línea.
pub fn split(ui: &Ui, g: &Ui2) -> [Rect; 3] {
    let r = ui.available_rect_before_wrap();
    let (a, b) = (r.left() + r.width() * 0.25, r.left() + r.width() * 0.65);
    let cols = [
        Rect::from_min_max(r.min, pos2(a - 1.0, r.bottom())),
        Rect::from_min_max(pos2(a + 1.0, r.top()), pos2(b - 1.0, r.bottom())),
        Rect::from_min_max(pos2(b + 1.0, r.top()), r.max),
    ];
    for x in [a, b] {
        ui.painter().vline(x, r.y_range(), egui::Stroke::new(1.0, g.palette.border));
    }
    cols
}

/// Dibuja `f` dentro de `rect` con su propio `Ui` (y su propia barra de desplazamiento).
pub fn in_rect<R>(ui: &mut Ui, rect: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect.shrink2(Vec2::new(4.0, 0.0))), f).inner
}

/// Columna lateral sencilla: icono y nombre. Devuelve el nombre pulsado.
pub fn column(ui: &mut Ui, g: &mut Ui2, listing: &Listing, highlight: Option<&str>, id: &str) -> Option<String> {
    let p = *g.palette;
    if let Some(err) = &listing.error {
        ui.label(egui::RichText::new(err).color(p.text_dim));
        return None;
    }
    if !listing.loading && listing.order.is_empty() {
        ui.add_space(12.0);
        ui.vertical_centered(|ui| ui.label(egui::RichText::new("Vacía").color(p.text_dim)));
        return None;
    }
    let mut clicked = None;
    let width = ui.available_width();
    let h = p.row_height;
    let mut area = egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]);
    // Que la carpeta resaltada se vea al abrir la columna.
    let scroll_id = Id::unique(("miller-scrolled", id, highlight.map(str::to_owned)));
    if !listing.loading
        && !ui.data(|d| d.get_temp::<bool>(scroll_id).unwrap_or(false))
        && let Some(row) = highlight.and_then(|n| listing.order.iter().position(|&i| &*listing.entries[i as usize].name == n))
    {
        area = area.vertical_scroll_offset((row as f32 * h - 3.0 * h).max(0.0));
        ui.data_mut(|d| d.insert_temp(scroll_id, true));
    }
    area.show_rows(ui, h, listing.order.len(), |ui, range| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for row in range {
            let entry = &listing.entries[listing.order[row] as usize];
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, h), Sense::click());
            let rect = rect.shrink2(Vec2::new(2.0, 1.0));
            if highlight == Some(&*entry.name) {
                ui.painter().rect_filled(rect, p.radius.min(4), p.selection);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, p.radius.min(4), p.hover);
            }
            let icon = Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), Vec2::splat(16.0));
            paint_icon(ui, g, Icon::Kind(entry.kind), p.kind_color(entry.kind), icon);
            let color = if entry.is_hidden() { p.text_dim } else { p.text };
            let galley = elided(ui, &entry.name, FontId::proportional(13.5), color, rect.width() - 46.0);
            let at = Align2::LEFT_CENTER.anchor_size(pos2(rect.left() + 28.0, rect.center().y), galley.size());
            ui.painter().galley(at.min, galley, color);
            if entry.is_dir() {
                ui.painter().text(
                    pos2(rect.right() - 8.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    "›",
                    FontId::proportional(14.0),
                    p.text_dim,
                );
            }
            if resp.clicked() {
                clicked = Some(entry.name.to_string());
            }
        }
    });
    clicked
}

/// Acción al pulsar en una columna lateral: entrar en la carpeta o, si es un
/// archivo, ir a su carpeta con él seleccionado.
pub fn pick(dir: &std::path::Path, name: &str, listing: &Listing) -> Action {
    let is_dir = listing.find(name).is_some_and(|i| listing.entries[i as usize].is_dir());
    if is_dir { Action::Navigate(rx_core::nav::Location::Path(dir.join(name))) } else { Action::Reveal(dir.join(name)) }
}
