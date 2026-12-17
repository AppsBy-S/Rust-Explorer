//! La aplicación: une el estado, los trabajadores de fondo y las vistas.
//!
//! El ciclo de cada fotograma es siempre el mismo:
//! 1. recoger los resultados que han llegado de los hilos de fondo,
//! 2. dibujar (las vistas anotan acciones),
//! 3. aplicar las acciones y los atajos de teclado.
//!
//! egui solo ejecuta este ciclo cuando pasa algo (ratón, teclado, un hilo que
//! pide `request_repaint`). Con la ventana quieta, el proceso duerme.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Color32, Frame, Key, Margin, PointerButton, Theme, ThemePreference, Ui, ViewportCommand};
use rx_core::ListOptions;
use rx_core::nav::Location;
use rx_win::{DriveInfo, KnownFolder, Material};

use crate::Args;
use crate::bench::Bench;
use crate::icons::IconCache;
use crate::state::{Listing, Tab};
use crate::theme::{self, Appearance, Palette, ThemeChoice};
use crate::views::{self, Action, Ui2};
use crate::workers::{Event, Workers};

pub struct ExplorerApp {
    workers: Workers,
    tab: Tab,
    icons: IconCache,
    appearance: Appearance,
    /// Último material/tema enviado a DWM, para no repetir la llamada cada fotograma.
    applied_backdrop: Option<(Material, bool)>,
    /// Último tema aplicado a egui (oscuro, animaciones).
    applied_style: Option<(bool, bool)>,
    palette: Palette,
    type_names: HashMap<Option<String>, String>,
    drives: Vec<DriveInfo>,
    quick: Vec<(KnownFolder, PathBuf)>,
    notice: Option<(String, Instant)>,
    /// Al subir de carpeta, seleccionamos la carpeta de la que venimos (como Windows).
    pending_focus: Option<String>,
    show_settings: bool,
    last_ppp: f32,
    bench: Option<Bench>,
}

impl ExplorerApp {
    pub fn new(cc: &eframe::CreationContext<'_>, args: Args, startup_ms: f64) -> Self {
        install_fonts(&cc.egui_ctx);

        // Carpetas conocidas: solo leen el registro, son rápidas (< 1 ms).
        let quick = KnownFolder::QUICK_ACCESS
            .iter()
            .filter_map(|&kf| rx_win::known_folder(kf).map(|p| (kf, p)))
            .collect();

        let start = match args.start {
            Some(p) => Location::Path(p),
            None => Location::Home,
        };
        let mut app = Self {
            workers: Workers::new(cc.egui_ctx.clone()),
            tab: Tab::new(start),
            icons: IconCache::default(),
            appearance: Appearance::default(),
            applied_backdrop: None,
            applied_style: None,
            palette: Palette::cristal(true),
            type_names: HashMap::new(),
            drives: Vec::new(),
            quick,
            notice: None,
            pending_focus: None,
            show_settings: false,
            last_ppp: 0.0,
            bench: args.bench_out.map(|out| Bench::new(out, startup_ms)),
        };
        app.workers.refresh_drives();
        app.load_current(&cc.egui_ctx);
        app
    }

    /// Arranca la carga de lo que haya en la ubicación actual.
    fn load_current(&mut self, ctx: &egui::Context) {
        self.tab.selection.clear();
        self.tab.address_edit = None;
        // Clonamos la ubicación para no tener prestado `self.tab` mientras lo modificamos.
        let title = match self.tab.location().clone() {
            Location::Path(path) => {
                let generation = self.workers.list(path.clone(), ListOptions::default());
                self.tab.listing = Listing::new(generation);
                path.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string())
            }
            Location::ThisPc => {
                self.tab.listing = Listing::empty();
                self.workers.refresh_drives();
                "Este equipo".into()
            }
            Location::Home => {
                self.tab.listing = Listing::empty();
                "Inicio".into()
            }
        };
        ctx.send_viewport_cmd(ViewportCommand::Title(format!("{title} — Rust Explorer")));
    }

    fn drain_events(&mut self) {
        // `try_iter` no bloquea: recoge lo que haya ahora mismo y sigue.
        while let Ok(event) = self.workers.rx.try_recv() {
            match event {
                Event::Batch { generation, entries } if generation == self.tab.listing.generation => {
                    let from = self.tab.listing.entries.len();
                    self.tab.listing.push_batch(entries, self.tab.sort);
                    if let Some(name) = &self.pending_focus
                        && let Some(pos) = self.tab.listing.entries[from..].iter().position(|e| &*e.name == name)
                    {
                        self.tab.selection.select_only((from + pos) as u32);
                        self.tab.scroll_to_focus = true;
                        self.pending_focus = None;
                    }
                }
                Event::Done { generation, elapsed, summary } if generation == self.tab.listing.generation => {
                    self.tab.listing.loading = false;
                    self.tab.listing.hidden = summary.hidden_skipped;
                    self.tab.listing.elapsed = Some(elapsed);
                    self.tab.scroll_to_focus = true;
                    self.pending_focus = None;
                }
                Event::Failed { generation, error } if generation == self.tab.listing.generation => {
                    self.tab.listing.loading = false;
                    self.tab.listing.error = Some(error);
                }
                // Lotes de una carpeta que ya no estamos viendo: se descartan.
                Event::Batch { .. } | Event::Done { .. } | Event::Failed { .. } => {}
                Event::TypeName { ext, name } => {
                    self.type_names.insert(ext, name);
                }
                Event::Drives(d) => self.drives = d,
                Event::Notice(text) => self.notice = Some((text, Instant::now())),
            }
        }
    }

    fn apply(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::Navigate(loc) => {
                self.pending_focus = None;
                self.tab.history.push(loc);
                self.load_current(ctx);
            }
            Action::Back => {
                if self.tab.history.back().is_some() {
                    self.load_current(ctx);
                }
            }
            Action::Forward => {
                if self.tab.history.forward().is_some() {
                    self.load_current(ctx);
                }
            }
            Action::Up => {
                if let Some(parent) = self.tab.location().parent() {
                    self.pending_focus = self
                        .tab
                        .location()
                        .as_path()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned());
                    let focus = self.pending_focus.take();
                    self.tab.history.push(parent);
                    self.load_current(ctx);
                    self.pending_focus = focus;
                }
            }
            Action::Refresh => self.load_current(ctx),
            Action::Open(idx) => {
                let Some(dir) = self.tab.location().as_path().map(|p| p.to_path_buf()) else { return };
                let entry = &self.tab.listing.entries[idx as usize];
                let path = dir.join(&*entry.name);
                if entry.is_dir() {
                    self.apply(Action::Navigate(Location::Path(path)), ctx);
                } else {
                    self.workers.open_file(path);
                }
            }
        }
    }

    /// Atajos de teclado. Solo si ningún campo de texto tiene el foco.
    fn keyboard(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        // Botones laterales del ratón (atrás / adelante), aunque haya un campo activo.
        ctx.input(|i| {
            if i.pointer.button_pressed(PointerButton::Extra1) {
                actions.push(Action::Back);
            }
            if i.pointer.button_pressed(PointerButton::Extra2) {
                actions.push(Action::Forward);
            }
        });
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let tab = &mut self.tab;
        let rows = tab.listing.order.len();
        let (m, keys) = ctx.input(|i| {
            let keys: Vec<Key> = [
                Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::Home, Key::End,
                Key::PageUp, Key::PageDown, Key::Enter, Key::Backspace, Key::F5, Key::F4,
                Key::L, Key::D, Key::A, Key::Escape,
            ]
            .into_iter()
            .filter(|&k| i.key_pressed(k))
            .collect();
            (i.modifiers, keys)
        });

        for key in keys {
            match key {
                Key::ArrowLeft if m.alt => actions.push(Action::Back),
                Key::ArrowRight if m.alt => actions.push(Action::Forward),
                Key::ArrowUp if m.alt => actions.push(Action::Up),
                Key::Backspace => actions.push(Action::Up),
                Key::F5 => actions.push(Action::Refresh),
                Key::F4 => tab.address_edit = Some(address_text(tab.location())),
                Key::L if m.command => tab.address_edit = Some(address_text(tab.location())),
                Key::D if m.alt => tab.address_edit = Some(address_text(tab.location())),
                Key::A if m.command => {
                    tab.selection.items = tab.listing.order.iter().copied().collect();
                }
                Key::Escape => tab.selection.clear(),
                Key::Enter => {
                    if let Some(f) = tab.selection.focus {
                        actions.push(Action::Open(f));
                    }
                }
                Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::PageUp | Key::PageDown
                    if rows > 0 && !m.alt =>
                {
                    let current = tab.selection.focus.and_then(|f| tab.listing.row_of(f));
                    let page = 15;
                    let target = match (key, current) {
                        (Key::Home, _) => 0,
                        (Key::End, _) => rows - 1,
                        (_, None) => 0,
                        (Key::ArrowUp, Some(r)) => r.saturating_sub(1),
                        (Key::ArrowDown, Some(r)) => (r + 1).min(rows - 1),
                        (Key::PageUp, Some(r)) => r.saturating_sub(page),
                        (Key::PageDown, Some(r)) => (r + page).min(rows - 1),
                        _ => 0,
                    };
                    let idx = tab.listing.order[target];
                    if m.shift {
                        tab.selection.select_range(&tab.listing, idx);
                    } else {
                        tab.selection.select_only(idx);
                    }
                    tab.scroll_to_focus = true;
                }
                _ => {}
            }
        }
    }

    /// Aplica tema y material solo cuando cambian (son llamadas relativamente caras).
    fn sync_appearance(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let a = self.appearance;
        let dark = match a.theme {
            ThemeChoice::Dark => true,
            ThemeChoice::Light => false,
            ThemeChoice::System => ctx.system_theme().is_none_or(|t| t == Theme::Dark),
        };
        if self.applied_style != Some((dark, a.animations)) {
            self.palette = Palette::cristal(dark);
            ctx.set_theme(if dark { ThemePreference::Dark } else { ThemePreference::Light });
            let visuals = theme::visuals(dark, &self.palette);
            ctx.set_visuals_of(if dark { Theme::Dark } else { Theme::Light }, visuals);
            ctx.all_styles_mut(|s| {
                // Animaciones de menos de 150 ms, o ninguna.
                s.animation_time = if a.animations { 0.12 } else { 0.0 };
                s.spacing.button_padding = egui::vec2(8.0, 4.0);
            });
            self.icons.clear();
            self.applied_style = Some((dark, a.animations));
        }
        if self.applied_backdrop != Some((a.material, dark)) {
            if let Err(e) = rx_win::set_backdrop(frame, a.material, dark) {
                self.notice = Some((format!("Efecto de vidrio no disponible: {e}"), Instant::now()));
            }
            self.applied_backdrop = Some((a.material, dark));
        }
        // Si cambia la escala de la pantalla, los iconos se vuelven a rasterizar.
        let ppp = ctx.pixels_per_point();
        if ppp != self.last_ppp {
            self.icons.clear();
            self.last_ppp = ppp;
        }
    }
}

impl eframe::App for ExplorerApp {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_events();
        self.sync_appearance(&ctx, frame);

        // Fondo: el tinte sobre el material. Con "Sólido" el tinte es opaco.
        let opacity = if self.appearance.material == Material::Solid { 1.0 } else { self.appearance.tint_opacity };
        ui.painter().rect_filled(ui.max_rect(), 0, self.palette.tint.gamma_multiply(opacity));

        let mut actions = Vec::new();
        let mut visible_rows = 0;
        let palette = self.palette;
        let mut g = Ui2 { icons: &mut self.icons, palette: &palette };

        egui::Panel::top("toolbar")
            .frame(Frame::NONE.inner_margin(Margin::symmetric(8, 6)))
            .show(ui, |ui| {
                views::toolbar::show(ui, &mut g, &mut self.tab, &self.drives, &mut self.show_settings, &mut actions);
            });

        egui::Panel::bottom("status")
            .frame(Frame::NONE.inner_margin(Margin::symmetric(14, 4)))
            .show(ui, |ui| {
                let notice = self.notice.as_ref().map(|n| n.0.as_str());
                views::status::show(ui, &g, &self.tab, notice);
            });

        egui::Panel::left("sidebar")
            .resizable(true)
            .default_size(230.0)
            .size_range(160.0..=420.0)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(8, 0)).fill(palette.panel))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    views::sidebar::show(ui, &mut g, self.tab.location(), &self.quick, &self.drives, &mut actions);
                });
            });

        egui::CentralPanel::no_frame().show(ui, |ui| {
            let content = Frame::NONE.inner_margin(Margin { left: 8, right: 4, top: 4, bottom: 0 });
            content.show(ui, |ui| match self.tab.location().clone() {
                Location::Home => views::places::home(ui, &mut g, &self.quick, &self.drives, &mut actions),
                Location::ThisPc => views::places::this_pc(ui, &mut g, &self.drives, &mut actions),
                Location::Path(_) => {
                    if let Some(err) = &self.tab.listing.error {
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| ui.label(egui::RichText::new(err).size(15.0).color(palette.text_dim)));
                    } else {
                        let out = views::details::show(ui, &mut g, &mut self.tab, &self.type_names, &mut self.workers, &mut actions);
                        visible_rows = out.visible_rows;
                        if !self.tab.listing.loading && self.tab.listing.entries.is_empty() {
                            let r = ui.max_rect();
                            ui.painter().text(
                                egui::pos2(r.center().x, r.top() + 80.0),
                                egui::Align2::CENTER_CENTER,
                                "Esta carpeta está vacía.",
                                egui::FontId::proportional(14.0),
                                palette.text_dim,
                            );
                        }
                    }
                }
            });
        });

        if self.show_settings {
            views::settings::show(&ctx, &mut self.show_settings, &mut self.appearance);
        }

        self.keyboard(&ctx, &mut actions);
        for action in actions {
            self.apply(action, &ctx);
        }

        // Los avisos desaparecen solos a los 6 s.
        if let Some((_, t)) = &self.notice {
            let left = Duration::from_secs(6).saturating_sub(t.elapsed());
            if left.is_zero() {
                self.notice = None;
            } else {
                ctx.request_repaint_after(left);
            }
        }

        if let Some(bench) = &mut self.bench {
            let done = !self.tab.listing.loading;
            if bench.on_frame(&ctx, visible_rows, done, self.tab.listing.entries.len()) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// Color con el que se limpia la ventana antes de dibujar. Transparente para
    /// que se vea el material de DWM; con "Sólido" no importa porque pintamos encima.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }
}

fn address_text(loc: &Location) -> String {
    match loc {
        Location::Path(p) => p.display().to_string(),
        _ => String::new(),
    }
}

/// Usa la fuente de Windows 11 (Segoe UI Variable) si está, leyéndola del sistema.
///
/// No la incluimos en el ejecutable: es de Microsoft y no se puede redistribuir,
/// pero sí usar la que ya trae Windows. Leer ~1 MB al arrancar cuesta ~1 ms con
/// el archivo en caché. Las fuentes por defecto de egui quedan detrás como
/// respaldo para símbolos que Segoe no tenga.
fn install_fonts(ctx: &egui::Context) {
    let fonts_dir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into()).join("Fonts");
    let candidates = ["SegUIVar.ttf", "segoeui.ttf"];
    let Some(bytes) = candidates.iter().find_map(|f| std::fs::read(fonts_dir.join(f)).ok()) else { return };

    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("segoe".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        if let Some(list) = fonts.families.get_mut(&family)
            && family == egui::FontFamily::Proportional
        {
            list.insert(0, "segoe".into());
        }
    }
    ctx.set_fonts(fonts);
}
