//! Selector de skins: una tarjeta por skin con una miniatura dibujada a partir de
//! sus propios colores y distribución (no hace falta ninguna imagen: si editas la
//! skin, la miniatura cambia sola).

use egui::{Align2, Color32, Context, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use rx_core::FileKind;
use rx_skin::{LayoutKind, Skin, SkinInfo};

use super::{Action, elided};
use crate::theme::Palette;

const CARD: Vec2 = vec2(196.0, 176.0);
const THUMB_H: f32 = 112.0;

pub fn show(ctx: &Context, open: &mut bool, list: &[SkinInfo], current: &str, dark: bool, p: &Palette, actions: &mut Vec<Action>) {
    egui::Window::new("Skins")
        .open(open)
        .collapsible(false)
        .resizable(true)
        .default_width(640.0)
        .default_pos(ctx.content_rect().center() - vec2(320.0, 240.0))
        .show(ctx, |ui| {
            ui.label(RichText::new("Elige una skin. Cambia colores, letra, iconos y distribución al momento.").color(p.text_dim));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(440.0).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                    for info in list {
                        if card(ui, info, info.id == current, dark, p) {
                            actions.push(Action::SetSkin(info.id.clone()));
                        }
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Abrir la carpeta de mis skins").clicked() {
                    actions.push(Action::OpenSkinsFolder);
                }
                if ui.button("Volver a leer").clicked() {
                    actions.push(Action::RefreshSkins);
                }
            });
            ui.label(
                RichText::new("Para hacer la tuya, copia una carpeta de skin ahí y edita su skin.toml: se recarga sola al guardar. Ver SKINS.md.")
                    .size(11.5)
                    .color(p.text_dim),
            );
        });
}

/// Una tarjeta. Devuelve `true` si se pulsó.
fn card(ui: &mut Ui, info: &SkinInfo, current: bool, dark: bool, p: &Palette) -> bool {
    let (rect, resp) = ui.allocate_exact_size(CARD, Sense::click());
    let painter = ui.painter();
    let fill = if resp.hovered() { p.hover } else { p.panel };
    painter.rect_filled(rect, 8, fill);
    let stroke = if current { Stroke::new(2.0, p.accent) } else { Stroke::new(1.0, p.border) };
    painter.rect_stroke(rect, 8, stroke, StrokeKind::Inside);

    let thumb = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(CARD.x - 16.0, THUMB_H));
    let text_top = thumb.bottom() + 6.0;
    match &info.result {
        Ok(loaded) => {
            miniature(ui, thumb, &loaded.skin, dark);
            let title = if current { format!("{} · en uso", loaded.skin.meta.name) } else { loaded.skin.meta.name.clone() };
            let g = elided(ui, &title, FontId::proportional(14.0), p.text, thumb.width());
            ui.painter().galley(pos2(thumb.left(), text_top), g, p.text);
            let mut job = egui::text::LayoutJob::simple(
                loaded.skin.meta.description.clone(),
                FontId::proportional(11.5),
                p.text_dim,
                thumb.width(),
            );
            job.wrap.max_rows = 2;
            let g = ui.painter().layout_job(job);
            ui.painter().galley(pos2(thumb.left(), text_top + 19.0), g, p.text_dim);
        }
        Err(e) => {
            ui.painter().rect_filled(thumb, 6, Color32::from_rgba_unmultiplied(255, 80, 80, 30));
            let mut job = egui::text::LayoutJob::simple(e.clone(), FontId::monospace(10.0), p.text, thumb.width() - 8.0);
            job.wrap.max_rows = 8;
            let g = ui.painter().layout_job(job);
            ui.painter().galley(thumb.min + vec2(4.0, 4.0), g, p.text);
            let g = elided(ui, &format!("{} (con errores)", info.id), FontId::proportional(14.0), p.text, thumb.width());
            ui.painter().galley(pos2(thumb.left(), text_top), g, p.text);
        }
    }
    let resp = match &info.result {
        Ok(l) => resp.on_hover_text(format!("Carpeta: {}", l.dir.as_ref().map_or("incluida en la app".into(), |d| d.display().to_string()))),
        Err(_) => resp,
    };
    resp.clicked() && info.result.is_ok()
}

/// La ventana en miniatura con los colores y la distribución de la skin.
fn miniature(ui: &Ui, r: Rect, skin: &Skin, dark: bool) {
    let theme_dark = match skin.window.theme {
        rx_skin::ThemeKind::Claro => false,
        rx_skin::ThemeKind::Oscuro => true,
        rx_skin::ThemeKind::Sistema => dark,
    };
    let s = Palette::from_skin(skin, theme_dark);
    let painter = ui.painter_at(r);
    let rad = s.radius.min(6);
    painter.rect_filled(r, rad, s.tint.to_opaque());
    let layout = skin.layout.kind;
    let sidebar = skin.layout.sidebar && layout != LayoutKind::Minimal;
    let commands = skin.layout.command_bar && layout != LayoutKind::Minimal;

    // Barra de direcciones.
    let mut y = r.top() + 6.0;
    painter.rect_filled(Rect::from_min_size(pos2(r.left() + 26.0, y), vec2(r.width() - 32.0, 10.0)), rad.min(3), s.panel);
    for i in 0..3 {
        painter.circle_filled(pos2(r.left() + 6.0 + i as f32 * 7.0, y + 5.0), 1.8, s.text_dim);
    }
    y += 14.0;
    if commands {
        for i in 0..6 {
            painter.rect_filled(Rect::from_min_size(pos2(r.left() + 6.0 + i as f32 * 11.0, y + 1.0), vec2(7.0, 6.0)), 1, s.text_dim.gamma_multiply(0.7));
        }
        y += 11.0;
    }
    let mut left = r.left() + 4.0;
    if sidebar {
        let side = Rect::from_min_max(pos2(r.left(), y), pos2(r.left() + 42.0, r.bottom()));
        painter.rect_filled(side, 0, s.panel);
        for i in 0..6 {
            let ly = y + 5.0 + i as f32 * 9.0;
            painter.rect_filled(Rect::from_min_size(pos2(side.left() + 5.0, ly), vec2(5.0, 5.0)), 1, s.kind_color(FileKind::Folder));
            painter.rect_filled(Rect::from_min_size(pos2(side.left() + 13.0, ly + 1.0), vec2(22.0, 3.0)), 1, s.text_dim);
        }
        left = side.right() + 4.0;
    }
    let content = Rect::from_min_max(pos2(left, y + 2.0), pos2(r.right() - 4.0, r.bottom() - 4.0));
    let kinds = [FileKind::Folder, FileKind::Folder, FileKind::Image, FileKind::Code, FileKind::Document, FileKind::Archive, FileKind::Audio];
    let row = 10.0;

    let column = |area: Rect, selected: usize, name_w: f32| {
        for (i, k) in kinds.iter().enumerate() {
            let top = area.top() + i as f32 * row;
            if top + row > area.bottom() {
                break;
            }
            let line = Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), row - 1.0));
            if i == selected {
                painter.rect_filled(line, rad.min(2), s.selection);
            }
            if s.ascii_icons {
                painter.text(pos2(line.left() + 2.0, line.center().y), Align2::LEFT_CENTER, crate::theme::ascii_label(*k), FontId::monospace(6.0), s.kind_color(*k));
            } else {
                painter.rect_filled(Rect::from_min_size(pos2(line.left() + 2.0, top + 2.0), vec2(6.0, 5.0)), 1, s.kind_color(*k));
            }
            let w = (name_w * (0.55 + 0.1 * (i % 4) as f32)).min(line.width() - 14.0);
            painter.rect_filled(Rect::from_min_size(pos2(line.left() + 14.0, top + 3.5), vec2(w, 2.5)), 1, s.text);
        }
    };
    if layout == LayoutKind::Columnas {
        let w = content.width();
        let (a, b) = (content.left() + w * 0.28, content.left() + w * 0.64);
        for x in [a, b] {
            painter.vline(x, content.y_range(), Stroke::new(1.0, s.border));
        }
        column(Rect::from_min_max(content.min, pos2(a - 2.0, content.bottom())), 1, 30.0);
        column(Rect::from_min_max(pos2(a + 2.0, content.top()), pos2(b - 2.0, content.bottom())), 2, 40.0);
        column(Rect::from_min_max(pos2(b + 2.0, content.top()), content.max), 9, 34.0);
    } else {
        column(content, 2, content.width() * 0.6);
    }
    if skin.layout.status_bar && layout != LayoutKind::Minimal {
        painter.rect_filled(Rect::from_min_size(pos2(r.left() + 6.0, r.bottom() - 6.0), vec2(30.0, 2.0)), 1, s.text_dim);
    }
    if skin.effects.crt.enabled {
        let mut yy = r.top();
        while yy < r.bottom() {
            painter.hline(r.x_range(), yy, Stroke::new(1.0, Color32::from_black_alpha(50)));
            yy += 2.0;
        }
    }
    painter.rect_stroke(r, rad, Stroke::new(1.0, s.border), StrokeKind::Inside);
}
