//! Barra superior: atrás / adelante / subir / actualizar, barra de direcciones con
//! migas de pan y botón de ajustes.

use egui::{Align2, FontId, Key, Rect, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2};
use rx_core::nav::{Location, breadcrumbs};
use rx_win::DriveInfo;

use super::{Action, Ui2, icon_button, paint_icon};
use crate::icons::Icon;
use crate::state::Tab;

pub fn show(
    ui: &mut Ui,
    g: &mut Ui2,
    tab: &mut Tab,
    drives: &[DriveInfo],
    show_settings: &mut bool,
    focus_search: &mut bool,
    actions: &mut Vec<Action>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let h = &tab.history;
        if icon_button(ui, g, Icon::Back, h.can_back(), "Atrás (Alt+Izquierda)").clicked() {
            actions.push(Action::Back);
        }
        if icon_button(ui, g, Icon::Forward, h.can_forward(), "Adelante (Alt+Derecha)").clicked() {
            actions.push(Action::Forward);
        }
        let can_up = tab.location().parent().is_some();
        if icon_button(ui, g, Icon::Up, can_up, "Subir (Alt+Arriba)").clicked() {
            actions.push(Action::Up);
        }
        if icon_button(ui, g, Icon::Refresh, true, "Actualizar (F5)").clicked() {
            actions.push(Action::Refresh);
        }
        ui.add_space(6.0);

        // La barra de direcciones ocupa todo menos el botón de ajustes de la derecha.
        let search_w = (ui.available_width() * 0.25).clamp(160.0, 280.0);
        let width = ui.available_width() - 40.0 - search_w - 6.0;
        let (rect, bg) = ui.allocate_exact_size(Vec2::new(width.max(80.0), 32.0), Sense::click());
        address_bar(ui, g, tab, drives, rect, &bg, actions);
        ui.add_space(6.0);
        search_box(ui, g, tab, search_w, focus_search, actions);

        ui.add_space(4.0);
        if icon_button(ui, g, Icon::Settings, true, "Aspecto").clicked() {
            *show_settings = !*show_settings;
        }
    });
}

fn address_bar(
    ui: &mut Ui,
    g: &mut Ui2,
    tab: &mut Tab,
    drives: &[DriveInfo],
    rect: Rect,
    bg: &egui::Response,
    actions: &mut Vec<Action>,
) {
    let p = g.palette;
    ui.painter().rect_filled(rect, p.radius, p.panel);
    ui.painter().rect_stroke(rect, p.radius, Stroke::new(1.0, p.border), StrokeKind::Inside);

    // --- Modo edición: un campo de texto con la ruta completa -----------------
    if let Some(text) = &mut tab.address_edit {
        let inner = rect.shrink2(Vec2::new(8.0, 4.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        let edit = child.add(
            TextEdit::singleline(text)
                .frame(egui::Frame::NONE)
                .font(FontId::proportional(14.0))
                .desired_width(inner.width())
                .align(egui::Align2::LEFT_CENTER),
        );
        // La primera vez, ponemos el foco y seleccionamos todo el texto.
        if !edit.has_focus() && !edit.lost_focus() {
            edit.request_focus();
        }
        if edit.lost_focus() {
            let submitted = ui.input(|i| i.key_pressed(Key::Enter));
            let target = text.trim().trim_matches('"').to_string();
            tab.address_edit = None;
            if submitted && !target.is_empty() {
                actions.push(Action::Navigate(Location::Path(target.into())));
            }
        }
        return;
    }

    // --- Modo normal: migas de pan --------------------------------------------
    // Clic en el hueco libre de la barra → pasar a modo edición.
    if bg.clicked() {
        tab.address_edit = Some(match tab.location() {
            Location::Path(p) => p.display().to_string(),
            _ => String::new(),
        });
    }

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(6.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let ui = &mut child;
    ui.spacing_mut().item_spacing.x = 0.0;

    let (icon, root_label) = match tab.location() {
        Location::Home => (Icon::Home, "Inicio"),
        Location::ThisPc | Location::Path(_) | Location::Search { .. } => (Icon::Pc, "Este equipo"),
    };
    let (irect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
    paint_icon(ui, g, icon, p.accent, Rect::from_center_size(irect.center(), Vec2::splat(16.0)));
    chevron(ui, g);
    if crumb(ui, g, root_label).clicked() && *tab.location() != Location::Home {
        actions.push(Action::Navigate(Location::ThisPc));
    }

    let Some(path) = tab.location().dir() else { return };
    let crumbs = breadcrumbs(path);
    let search = match tab.location() {
        Location::Search { query, .. } => Some(query.clone()),
        _ => None,
    };

    // Si hay muchas migas, mostramos la primera, "…" y las tres últimas.
    let collapse = crumbs.len() > 5;
    for (i, c) in crumbs.iter().enumerate() {
        if collapse && i > 0 && i < crumbs.len() - 3 {
            if i == 1 {
                chevron(ui, g);
                ui.menu_button("…", |ui| {
                    for hidden in &crumbs[1..crumbs.len() - 3] {
                        if ui.button(&hidden.label).clicked() {
                            actions.push(Action::Navigate(Location::Path(hidden.path.clone())));
                        }
                    }
                });
            }
            continue;
        }
        chevron(ui, g);
        // La raíz de una unidad se muestra con su nombre: "Disco local (C:)".
        let label = if i == 0 {
            drives
                .iter()
                .find(|d| d.root == c.path)
                .map(|d| d.display_name())
                .unwrap_or_else(|| c.label.clone())
        } else {
            c.label.clone()
        };
        if crumb(ui, g, &label).clicked() {
            actions.push(Action::Navigate(Location::Path(c.path.clone())));
        }
    }
    if let Some(q) = search {
        chevron(ui, g);
        crumb(ui, g, &format!("Resultados de «{q}»"));
    }
}

/// Caja de búsqueda: al escribir filtra la carpeta actual al instante; con Intro
/// busca también en todas las subcarpetas (en segundo plano).
fn search_box(ui: &mut Ui, g: &mut Ui2, tab: &mut Tab, width: f32, focus: &mut bool, actions: &mut Vec<Action>) {
    let p = g.palette;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::hover());
    ui.painter().rect_filled(rect, p.radius, p.panel);
    ui.painter().rect_stroke(rect, p.radius, Stroke::new(1.0, p.border), StrokeKind::Inside);
    paint_icon(ui, g, Icon::Search, p.text_dim, Rect::from_center_size(rect.left_center() + Vec2::new(16.0, 0.0), Vec2::splat(14.0)));
    let inner = Rect::from_min_max(rect.min + Vec2::new(30.0, 4.0), rect.max - Vec2::new(8.0, 4.0));
    let hint = match tab.location() {
        Location::Path(p) => format!("Buscar en {}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())),
        Location::Search { .. } => "Buscar en los resultados".into(),
        _ => "Buscar".into(),
    };
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    let edit = child.add(
        TextEdit::singleline(&mut tab.filter_text)
            .frame(egui::Frame::NONE)
            .hint_text(hint)
            .font(FontId::proportional(14.0))
            .desired_width(inner.width())
            .align(egui::Align2::LEFT_CENTER),
    );
    if std::mem::take(focus) {
        edit.request_focus();
    }
    if edit.changed() {
        actions.push(Action::FilterChanged);
    }
    if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !tab.filter_text.trim().is_empty() {
        actions.push(Action::SearchRecursive(tab.filter_text.clone()));
    }
}

fn chevron(ui: &mut Ui, g: &mut Ui2) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(16.0, 22.0), Sense::hover());
    paint_icon(ui, g, Icon::Chevron, g.palette.text_dim, Rect::from_center_size(rect.center(), Vec2::splat(10.0)));
}

fn crumb(ui: &mut Ui, g: &mut Ui2, label: &str) -> egui::Response {
    let font = FontId::proportional(14.0);
    let galley = super::elided(ui, label, font, g.palette.text, 220.0);
    let size = Vec2::new(galley.size().x + 12.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 4, g.palette.hover);
    }
    let pos = Align2::CENTER_CENTER.anchor_size(rect.center(), galley.size());
    ui.painter().galley(pos.min, galley, g.palette.text);
    response
}
