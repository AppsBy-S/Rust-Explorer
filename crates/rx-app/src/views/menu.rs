//! Menú del clic derecho, al estilo del de Windows 11: lo más usado arriba y, al
//! final, **«Más opciones»**, que abre el menú clásico de Windows (con lo que
//! añaden otros programas: 7-Zip, antivirus, «Enviar a»…).

use std::path::{Path, PathBuf};

use egui::Ui;
use rx_core::archive;

use super::Action;
use crate::state::{Tab, ViewMode};

/// Menú sobre un elemento. Actúa sobre toda la selección (el elemento pulsado ya
/// se ha seleccionado antes, como en Windows).
pub fn item(ui: &mut Ui, tab: &Tab, idx: u32, dir: &Path, actions: &mut Vec<Action>) {
    let entry = &tab.listing.entries[idx as usize];
    let paths = tab.selected_paths();
    let single = paths.len() == 1;
    let mut push = |ui: &mut Ui, a: Action| {
        actions.push(a);
        ui.close();
    };

    if ui.button("Abrir").clicked() {
        push(ui, Action::Open(idx));
    }
    if entry.is_dir() && ui.button("Abrir en una pestaña nueva").clicked() {
        push(ui, Action::OpenInNewTab(dir.join(&*entry.name)));
    }
    if single && !entry.is_dir() && ui.button("Abrir con…").clicked() {
        push(ui, Action::OpenWith(paths[0].clone()));
    }
    ui.separator();
    if ui.button("Cortar").clicked() {
        push(ui, Action::ToClipboard { cut: true });
    }
    if ui.button("Copiar").clicked() {
        push(ui, Action::ToClipboard { cut: false });
    }
    if ui.button("Copiar como ruta").clicked() {
        let text = paths.iter().map(|p| format!("\"{}\"", p.display())).collect::<Vec<_>>().join("\r\n");
        ui.ctx().copy_text(text);
        ui.close();
    }
    if single && ui.button("Cambiar nombre").clicked() {
        push(ui, Action::StartRename);
    }
    if ui.button("Eliminar").clicked() {
        push(ui, Action::Delete { permanent: false });
    }
    ui.separator();
    let archives: Vec<PathBuf> = paths.iter().filter(|p| archive::is_archive(&p.to_string_lossy())).cloned().collect();
    if !archives.is_empty() {
        let label = if archives.len() == 1 {
            let dest = archive::extract_dest(&archives[0]);
            format!("Extraer en «{}»", dest.file_name().unwrap_or_default().to_string_lossy())
        } else {
            format!("Extraer {} archivos comprimidos", archives.len())
        };
        if ui.button(label).clicked() {
            push(ui, Action::Extract(archives));
        }
    }
    if ui.button("Comprimir en archivo ZIP").clicked() {
        push(ui, Action::CompressZip);
    }
    ui.separator();
    if ui.button("Propiedades").clicked() {
        push(ui, Action::Properties(paths.clone()));
    }
    if ui.button("Más opciones").on_hover_text("El menú clásico de Windows").clicked() {
        push(ui, Action::ShellMenu(paths));
    }
}

/// Menú sobre el hueco libre de la carpeta.
pub fn background(ui: &mut Ui, tab: &Tab, dir: &Path, show_hidden: bool, actions: &mut Vec<Action>) {
    ui.menu_button("Ver", |ui| {
        for (label, view) in [("Iconos grandes", ViewMode::Icons), ("Lista", ViewMode::List), ("Detalles", ViewMode::Details)] {
            if ui.radio(tab.view == view, label).clicked() {
                actions.push(Action::SetView(view));
                ui.close();
            }
        }
    });
    let mut push = |ui: &mut Ui, a: Action| {
        actions.push(a);
        ui.close();
    };
    if ui.checkbox(&mut show_hidden.clone(), "Mostrar archivos ocultos").clicked() {
        push(ui, Action::ToggleHidden);
    }
    if ui.button("Actualizar").clicked() {
        push(ui, Action::Refresh);
    }
    ui.separator();
    if ui.button("Pegar").clicked() {
        push(ui, Action::Paste);
    }
    if ui.button("Nueva carpeta").clicked() {
        push(ui, Action::NewFolder);
    }
    ui.separator();
    if ui.button("Propiedades de la carpeta").clicked() {
        push(ui, Action::Properties(vec![dir.to_path_buf()]));
    }
    if ui.button("Más opciones").on_hover_text("El menú clásico de Windows").clicked() {
        push(ui, Action::ShellMenu(Vec::new()));
    }
}
