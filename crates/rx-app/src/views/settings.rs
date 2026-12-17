//! Ventana "Aspecto": material, opacidad del tinte, tema y animaciones. Todo en vivo.

use egui::{Context, RichText, Slider};
use rx_win::Material;

use crate::theme::{Appearance, ThemeChoice};

pub fn show(ctx: &Context, open: &mut bool, a: &mut Appearance) {
    egui::Window::new("Aspecto")
        .open(open)
        .collapsible(false)
        .resizable(false)
        .default_width(300.0)
        .anchor(egui::Align2::RIGHT_TOP, [-12.0, 52.0])
        .show(ctx, |ui| {
            ui.label(RichText::new("Material").strong());
            ui.horizontal_wrapped(|ui| {
                ui.radio_value(&mut a.material, Material::Mica, "Mica");
                ui.radio_value(&mut a.material, Material::MicaAlt, "Mica Alt");
                ui.radio_value(&mut a.material, Material::Acrylic, "Acrylic");
                ui.radio_value(&mut a.material, Material::Solid, "Sólido");
            });
            ui.add_space(8.0);

            ui.label(RichText::new("Opacidad del tinte").strong());
            ui.add_enabled(
                a.material != Material::Solid,
                Slider::new(&mut a.tint_opacity, 0.0..=1.0).show_value(false).text("transparente → translúcido"),
            );
            ui.label(
                RichText::new("Windows no permite a las apps cambiar el desenfoque: lo decide el material.")
                    .size(11.0)
                    .weak(),
            );
            ui.add_space(8.0);

            ui.label(RichText::new("Tema").strong());
            ui.horizontal(|ui| {
                ui.radio_value(&mut a.theme, ThemeChoice::System, "Sistema");
                ui.radio_value(&mut a.theme, ThemeChoice::Light, "Claro");
                ui.radio_value(&mut a.theme, ThemeChoice::Dark, "Oscuro");
            });
            ui.add_space(8.0);
            ui.checkbox(&mut a.animations, "Animaciones");
        });
}
