//! Barra de comandos, como la del Explorador de Windows 11: Nuevo, Cortar,
//! Copiar, Pegar, Renombrar, Eliminar y Deshacer.

use egui::Ui;

use super::{Action, Ui2, icon_button};
use crate::icons::Icon;
use crate::state::ViewMode;

/// Qué comandos tienen sentido ahora mismo (los demás se ven apagados).
pub struct Enabled {
    /// Estamos dentro de una carpeta (no en Inicio ni en Este equipo).
    pub in_folder: bool,
    pub has_selection: bool,
    pub single_selection: bool,
    pub can_undo: bool,
    pub undo_hint: String,
    pub view: ViewMode,
    pub show_hidden: bool,
    pub show_preview: bool,
}

pub fn show(ui: &mut Ui, g: &mut Ui2, e: &Enabled, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let sel = e.in_folder && e.has_selection;
        let buttons = [
            (Icon::NewFolder, e.in_folder, "Nueva carpeta (Ctrl+Mayús+N)", Action::NewFolder),
            (Icon::Cut, sel, "Cortar (Ctrl+X)", Action::ToClipboard { cut: true }),
            (Icon::Copy, sel, "Copiar (Ctrl+C)", Action::ToClipboard { cut: false }),
            (Icon::Paste, e.in_folder, "Pegar (Ctrl+V)", Action::Paste),
            (Icon::Rename, e.in_folder && e.single_selection, "Cambiar nombre (F2)", Action::StartRename),
            (Icon::Delete, sel, "Eliminar: a la papelera (Supr)", Action::Delete { permanent: false }),
        ];
        for (icon, enabled, tip, action) in buttons {
            if icon_button(ui, g, icon, enabled, tip).clicked() {
                actions.push(action);
            }
        }
        ui.add_space(6.0);
        let tip = if e.can_undo { format!("Deshacer {} (Ctrl+Z)", e.undo_hint) } else { "Nada que deshacer".into() };
        if icon_button(ui, g, Icon::Undo, e.can_undo, &tip).clicked() {
            actions.push(Action::Undo);
        }

        // A la derecha: vistas, ocultos y panel de vista previa.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let toggles = [
                (Icon::PreviewPane, e.show_preview, "Panel de vista previa (Alt+P)", Action::TogglePreview),
                (Icon::Eye, e.show_hidden, "Mostrar archivos ocultos (Ctrl+H)", Action::ToggleHidden),
            ];
            for (icon, on, tip, action) in toggles {
                if toggle(ui, g, icon, on, tip) {
                    actions.push(action);
                }
            }
            ui.add_space(8.0);
            let views = [
                (Icon::ViewDetails, ViewMode::Details, "Detalles (Ctrl+Mayús+6)"),
                (Icon::ViewList, ViewMode::List, "Lista (Ctrl+Mayús+5)"),
                (Icon::ViewIcons, ViewMode::Icons, "Iconos grandes (Ctrl+Mayús+2)"),
            ];
            for (icon, view, tip) in views {
                if toggle(ui, g, icon, e.view == view, tip) {
                    actions.push(Action::SetView(view));
                }
            }
        });
    });
}

/// Botón que se queda marcado mientras su opción está activa.
fn toggle(ui: &mut Ui, g: &mut Ui2, icon: Icon, on: bool, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(32.0), egui::Sense::click());
    if on {
        ui.painter().rect_filled(rect, g.palette.radius, g.palette.selection);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, g.palette.radius, g.palette.hover);
    }
    super::paint_icon(ui, g, icon, g.palette.text, egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(16.0)));
    resp.on_hover_text(tip).clicked()
}
