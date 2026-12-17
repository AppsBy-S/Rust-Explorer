//! Ventana "Aspecto": skin, material, opacidad del tinte, tema, animaciones y
//! efecto CRT. Todo se aplica en vivo y se recuerda para la próxima vez.

use egui::{Context, RichText, Slider};
use rx_win::Material;

use super::{Action, Integration};
use crate::theme::{Appearance, ThemeChoice};

pub fn show(
    ctx: &Context,
    open: &mut bool,
    a: &mut Appearance,
    skin_name: &str,
    integration: Option<rx_win::integration::Status>,
    compat_render: bool,
    actions: &mut Vec<Action>,
) {
    egui::Window::new("Aspecto")
        .open(open)
        .collapsible(false)
        .resizable(false)
        .default_width(300.0)
        .anchor(egui::Align2::RIGHT_TOP, [-12.0, 52.0])
        .show(ctx, |ui| {
            ui.label(RichText::new("Skin").strong());
            ui.horizontal(|ui| {
                ui.label(skin_name);
                if ui.button("Cambiar…").clicked() {
                    actions.push(Action::ToggleSkins);
                }
                if ui.button("Restablecer").on_hover_text("Volver al material y tema que trae la skin").clicked() {
                    actions.push(Action::ResetAppearance);
                }
            });
            ui.add_space(8.0);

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
            ui.checkbox(&mut a.crt, "Efecto CRT (líneas de barrido)");
            let mut compat = compat_render;
            if ui.checkbox(&mut compat, "Modo de dibujo compatible (DirectX)").changed() {
                actions.push(Action::SetCompatRender(compat));
            }
            ui.label(
                RichText::new("Solo si la ventana se queda en blanco. Arranca más lento y usa más memoria. Se aplica al reiniciar.")
                    .size(11.0)
                    .weak(),
            );
            ui.add_space(8.0);
            ui.collapsing("Integración con Windows (opcional)", |ui| {
                ui.label(
                    RichText::new("Solo afecta a tu usuario y se quita igual que se pone. Al desinstalar se quita sola.")
                        .size(11.0)
                        .weak(),
                );
                let Some(mut s) = integration else { return };
                let switches = [
                    (&mut s.folder_menu, Integration::FolderMenu, "«Abrir con Rust Explorer» en el clic derecho de las carpetas"),
                    (&mut s.default_folders, Integration::DefaultFolders, "Abrir las carpetas con Rust Explorer"),
                    (&mut s.win_e, Integration::WinE, "Win+E abre Rust Explorer"),
                ];
                for (value, which, label) in switches {
                    if ui.checkbox(value, label).changed() {
                        actions.push(Action::SetIntegration(which, *value));
                    }
                }
                if let Ok(exe) = std::env::current_exe() {
                    ui.label(RichText::new(format!("Se registra este programa: {}", exe.display())).size(11.0).weak());
                }
            });
        });
}
