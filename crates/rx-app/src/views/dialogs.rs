//! Panel de operaciones en curso y diálogos (conflicto, borrado definitivo, errores).

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use egui::{Id, Modal, ProgressBar, RichText, Ui};
use rx_core::format::{size_human, thousands};
use rx_core::ops::{Conflict, ConflictChoice};

use super::{Ui2, icon_button};
use crate::icons::Icon;
use crate::jobs::JobView;

/// Una fila por operación larga: título, barra, "x de y" y botón de cancelar.
pub fn jobs_panel(ui: &mut Ui, g: &mut Ui2, jobs: &[JobView]) {
    for job in jobs {
        ui.horizontal(|ui| {
            let p = &job.progress;
            let cancelling = job.cancel.load(Ordering::Relaxed);
            let title = if cancelling { format!("{} — cancelando…", job.title) } else { job.title.clone() };
            ui.label(RichText::new(title).size(13.0).color(g.palette.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, g, Icon::Close, !cancelling, "Cancelar").clicked() {
                    job.cancel.store(true, Ordering::Relaxed);
                }
                let detail = if p.files_total > 0 {
                    format!(
                        "{} de {} · {} de {}",
                        thousands(p.files_done),
                        thousands(p.files_total),
                        size_human(p.bytes_done),
                        size_human(p.bytes_total)
                    )
                } else {
                    "Preparando…".into()
                };
                ui.label(RichText::new(detail).size(12.0).color(g.palette.text_dim));
                // Proporción por bytes (lo que de verdad tarda); si son todo
                // carpetas vacías, por número de elementos.
                let fraction = if p.bytes_total > 0 {
                    p.bytes_done as f32 / p.bytes_total as f32
                } else if p.files_total > 0 {
                    p.files_done as f32 / p.files_total as f32
                } else {
                    0.0
                };
                let bar = ProgressBar::new(fraction.clamp(0.0, 1.0)).desired_height(6.0).fill(g.palette.accent);
                ui.add_sized([ui.available_width().max(60.0), 6.0], if job.started { bar } else { bar.animate(true) });
            });
        });
    }
}

/// Respuesta del usuario a un conflicto: (elección, aplicar a todos).
pub type ConflictAnswer = (ConflictChoice, bool);

/// Diálogo "Ya existe un elemento con ese nombre". Devuelve la respuesta cuando
/// el usuario elige; mientras tanto, `None`.
pub fn conflict(ctx: &egui::Context, g: &Ui2, c: &Conflict, apply_all: &mut bool, title: &str) -> Option<ConflictAnswer> {
    let mut answer = None;
    Modal::new(Id::unique("conflict")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.label(RichText::new(title).size(12.0).color(g.palette.text_dim));
        let name = c.dest.file_name().unwrap_or_default().to_string_lossy();
        let folder = c.dest.parent().map(|p| p.display().to_string()).unwrap_or_default();
        ui.label(RichText::new(format!("Ya existe «{name}» en {folder}")).size(15.0).strong());
        ui.add_space(8.0);
        let line = |label: &str, size: u64, t: Option<SystemTime>| {
            let date = t.map(|t| rx_win::time::format_filetime(system_time_to_filetime(t))).unwrap_or_default();
            format!("{label}: {} · {date}", size_human(size))
        };
        ui.label(RichText::new(line("Nuevo", c.source_size, c.source_modified)).color(g.palette.text_dim));
        ui.label(RichText::new(line("Existente", c.dest_size, c.dest_modified)).color(g.palette.text_dim));
        ui.add_space(10.0);
        ui.checkbox(apply_all, "Hacer lo mismo con todos los conflictos de esta operación");
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button("Reemplazar").on_hover_text("El archivo existente se envía a la papelera").clicked() {
                answer = Some((ConflictChoice::Replace, *apply_all));
            }
            if ui.button("Conservar ambos").on_hover_text("El nuevo se llamará «nombre (2)»").clicked() {
                answer = Some((ConflictChoice::KeepBoth, *apply_all));
            }
            if ui.button("Omitir").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some((ConflictChoice::Skip, *apply_all));
            }
        });
    });
    answer
}

/// Confirmación de Mayús+Supr. Devuelve `Some(true)` si confirma, `Some(false)` si cancela.
pub fn confirm_permanent_delete(ctx: &egui::Context, g: &Ui2, paths: &[PathBuf]) -> Option<bool> {
    let mut answer = None;
    Modal::new(Id::unique("confirm-delete")).show(ctx, |ui| {
        ui.set_width(420.0);
        let what = if paths.len() == 1 {
            format!("«{}»", paths[0].file_name().unwrap_or_default().to_string_lossy())
        } else {
            format!("estos {} elementos", thousands(paths.len() as u64))
        };
        ui.label(RichText::new(format!("¿Eliminar {what} definitivamente?")).size(15.0).strong());
        ui.add_space(6.0);
        ui.label(
            RichText::new("No irán a la papelera y no se podrán recuperar ni deshacer.").color(g.palette.text_dim),
        );
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            // "Cancelar" primero y con el foco: Intro por accidente no borra nada.
            let cancel = ui.button("Cancelar");
            if !ui.memory(|m| m.focused().is_some()) {
                cancel.request_focus();
            }
            if cancel.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(false);
            }
            let delete = egui::Button::new(RichText::new("Eliminar definitivamente").color(egui::Color32::WHITE))
                .fill(egui::Color32::from_rgb(0xc4, 0x2b, 0x1c));
            if ui.add(delete).clicked() {
                answer = Some(true);
            }
        });
    });
    answer
}

/// Lista de errores de la última operación. Devuelve `true` al cerrarla.
pub fn errors(ctx: &egui::Context, g: &Ui2, title: &str, list: &[String]) -> bool {
    let mut close = false;
    Modal::new(Id::unique("op-errors")).show(ctx, |ui| {
        ui.set_width(480.0);
        ui.label(RichText::new(title).size(15.0).strong());
        ui.add_space(6.0);
        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
            for e in list {
                ui.label(RichText::new(e).size(12.0).color(g.palette.text_dim));
            }
        });
        ui.add_space(10.0);
        if ui.button("Aceptar").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter)) {
            close = true;
        }
    });
    close
}

/// FILETIME = intervalos de 100 ns desde 1601; SystemTime cuenta desde 1970.
fn system_time_to_filetime(t: SystemTime) -> u64 {
    const EPOCH_DIFF_SECS: u64 = 11_644_473_600;
    let d = t.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    (d.as_secs() + EPOCH_DIFF_SECS) * 10_000_000 + u64::from(d.subsec_nanos() / 100)
}
