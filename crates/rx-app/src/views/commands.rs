//! Barra de comandos, como la del Explorador de Windows 11: Nuevo, Cortar,
//! Copiar, Pegar, Renombrar, Eliminar y Deshacer.

use egui::Ui;

use super::{Action, Ui2, icon_button};
use crate::icons::Icon;

/// Qué comandos tienen sentido ahora mismo (los demás se ven apagados).
pub struct Enabled {
    /// Estamos dentro de una carpeta (no en Inicio ni en Este equipo).
    pub in_folder: bool,
    pub has_selection: bool,
    pub single_selection: bool,
    pub can_undo: bool,
    pub undo_hint: String,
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
    });
}
