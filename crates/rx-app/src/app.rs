//! La aplicación: une el estado, los trabajadores de fondo y las vistas.
//!
//! El ciclo de cada fotograma es siempre el mismo:
//! 1. recoger los resultados que han llegado de los hilos de fondo,
//! 2. dibujar (las vistas anotan acciones),
//! 3. aplicar las acciones y los atajos de teclado.
//!
//! egui solo ejecuta este ciclo cuando pasa algo (ratón, teclado, un hilo que
//! pide `request_repaint`). Con la ventana quieta, el proceso duerme.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Color32, Frame, Key, Margin, PointerButton, Theme, ThemePreference, Ui, ViewportCommand};
use rx_core::ListOptions;
use rx_core::nav::Location;
use rx_core::ops::{Conflict, TransferKind};
use rx_core::undo::UndoStack;
use rx_win::{DriveInfo, KnownFolder, Material};

use crate::Args;
use crate::bench::Bench;
use crate::icons::IconCache;
use crate::jobs::{JobKind, JobResult, Jobs};
use crate::views::dialogs::ConflictAnswer;
use crate::preview::PreviewData;
use crate::state::{Listing, Staging, Tab, ViewMode};
use crate::thumbs::Thumbs;
use crate::watch::FolderWatch;
use crate::settings::{self, Settings};
use crate::theme::{self, Appearance, Palette, ThemeChoice};
use crate::views::miller::{Column, Miller};
use rx_skin::{Catalog, DefaultView, KeyPreset, LayoutKind, Loaded, SkinInfo};
use crate::views::{self, Action, DragPayload, Ui2};
use crate::workers::{Event, Workers};

pub struct ExplorerApp {
    workers: Workers,
    /// La pestaña visible. Ver `tabs` para el truco con el que guardamos las demás.
    tab: Tab,
    /// Todas las pestañas en orden. La posición `active` guarda un "hueco" (una
    /// pestaña vacía) porque la de verdad está en `tab`: así el resto del código usa
    /// `self.tab` sin índices, y cambiar de pestaña es intercambiar dos valores
    /// (`std::mem::swap`), sin copiar listados de miles de archivos.
    tabs: Vec<Tab>,
    active: usize,
    watch: FolderWatch,
    thumbs: Thumbs,
    show_hidden: bool,
    show_preview: bool,
    /// Vista previa pedida: ruta y, cuando llegan, sus datos.
    preview: Option<(PathBuf, Option<PreviewData>)>,
    /// La carpeta visible cambió en disco en este instante; recargamos cuando
    /// pasen unos milisegundos sin más cambios (ver `watch_tick`).
    dirty_since: Option<Instant>,
    /// Pedir el foco para la caja de búsqueda en el próximo fotograma (Ctrl+F).
    focus_search: bool,
    /// Escribir letras con la lista activa salta al primer nombre que empiece así.
    typeahead: (String, Instant),
    icons: IconCache,
    appearance: Appearance,
    /// Último material/tema enviado a DWM, para no repetir la llamada cada fotograma.
    applied_backdrop: Option<(Material, bool)>,
    /// Último tema aplicado a egui (oscuro, animaciones).
    applied_style: Option<(bool, bool, u64)>,
    palette: Palette,
    type_names: HashMap<Option<String>, String>,
    drives: Vec<DriveInfo>,
    quick: Vec<(KnownFolder, PathBuf)>,
    notice: Option<(String, Instant)>,
    /// Nombres a seleccionar en cuanto aparezcan en el listado: la carpeta de la
    /// que venimos al subir (como Windows), o lo recién pegado / renombrado.
    pending_select: Vec<String>,
    /// Nombre a poner en modo renombrar en cuanto aparezca (tras "Nueva carpeta").
    pending_rename: Option<String>,
    jobs: Jobs,
    undo: UndoStack,
    /// Conflictos esperando respuesta, en orden de llegada (uno visible a la vez).
    conflicts: VecDeque<(u64, Conflict, crossbeam_channel::Sender<ConflictAnswer>)>,
    conflict_apply_all: bool,
    /// Rutas pendientes de confirmar para Mayús+Supr.
    confirm_delete: Option<Vec<PathBuf>>,
    /// Errores de la última operación para mostrar en un diálogo.
    op_errors: Option<Vec<String>>,
    hwnd: Option<isize>,
    /// Tras arrastrar hacia otra app, Windows se queda el "soltar" del ratón:
    /// se lo reinyectamos a egui para que no crea que el botón sigue pulsado.
    release_pointer: bool,
    show_settings: bool,
    last_ppp: f32,
    bench: Option<Bench>,

    // --- Skins (Fase 4) ---
    settings: Settings,
    /// Lo último que se escribió en disco, y desde cuándo hay cambios sin guardar.
    saved_settings: Settings,
    settings_dirty: Option<Instant>,
    /// Guardar ajustes en disco (no en el benchmark ni con `--skin`).
    persist: bool,
    catalog: Catalog,
    skin: Loaded,
    /// Sube con cada skin aplicada: así `sync_appearance` sabe que hay que rehacer estilos.
    skin_rev: u64,
    skin_watch: FolderWatch,
    skin_dirty: Option<Instant>,
    show_skins: bool,
    /// Lista del selector (se lee al abrirlo, no en cada fotograma).
    skin_list: Option<Vec<SkinInfo>>,
    /// Fuentes instaladas en egui (para no recargarlas si la skin nueva usa las mismas).
    applied_fonts: Option<(Vec<String>, Vec<String>, Option<PathBuf>)>,
    /// Columnas laterales de la distribución "columnas".
    miller: Miller,
    /// Estado de la integración con Windows (se lee al abrir Aspecto).
    integration: Option<rx_win::integration::Status>,
    /// Comprimido que se está viendo por dentro: (archivo, su carpeta temporal).
    archive_view: Option<(PathBuf, PathBuf)>,
}

impl ExplorerApp {
    pub fn new(cc: &eframe::CreationContext<'_>, args: Args, startup_ms: f64) -> Self {
        // Carpetas conocidas: solo leen el registro, son rápidas (< 1 ms).
        let quick = KnownFolder::QUICK_ACCESS
            .iter()
            .filter_map(|&kf| rx_win::known_folder(kf).map(|p| (kf, p)))
            .collect();

        let start = match args.start {
            Some(p) => Location::Path(p),
            None => Location::Home,
        };
        let workers = Workers::new(cc.egui_ctx.clone());
        let jobs = Jobs::new(cc.egui_ctx.clone(), workers.sender());
        let watch = FolderWatch::new(workers.sender(), cc.egui_ctx.clone(), Event::FolderChanged);
        let skin_watch = FolderWatch::new(workers.sender(), cc.egui_ctx.clone(), Event::SkinChanged);

        // En el benchmark no se leen ajustes: así las medidas no dependen de ellos.
        // Con `--skin` tampoco: es una prueba de una sola vez.
        let persist = args.bench_out.is_none() && args.skin.is_none();
        let mut settings = if persist { settings::load() } else { Settings::default() };
        if let Some(id) = &args.skin {
            settings.skin = id.clone();
        }
        let catalog = Catalog::new(settings::skin_dirs());
        let mut notice = None;
        let skin = catalog.load(&settings.skin).unwrap_or_else(|e| {
            notice = Some((format!("No se pudo cargar la skin: {e}"), Instant::now()));
            // Cristal está dentro del ejecutable: si incluso esa fallase, valores por defecto.
            catalog.load("cristal").unwrap_or(Loaded { id: "cristal".into(), skin: rx_skin::Skin::default(), dir: None })
        });
        let appearance = settings.appearance.map(Appearance::from).unwrap_or_else(|| Appearance::from_skin(&skin.skin));
        let thumbs = Thumbs::new(workers.sender(), cc.egui_ctx.clone());
        let mut app = Self {
            tabs: vec![Tab::new(Location::Home)],
            active: 0,
            watch,
            thumbs,
            show_hidden: settings.show_hidden,
            show_preview: skin.skin.layout.preview_pane,
            preview: None,
            dirty_since: None,
            focus_search: false,
            typeahead: (String::new(), Instant::now()),
            workers,
            jobs,
            undo: UndoStack::default(),
            conflicts: VecDeque::new(),
            conflict_apply_all: false,
            confirm_delete: None,
            op_errors: None,
            hwnd: None,
            release_pointer: false,
            pending_rename: None,
            tab: Tab::new(start),
            icons: IconCache::default(),
            appearance,
            applied_backdrop: None,
            applied_style: None,
            palette: Palette::from_skin(&skin.skin, true),
            type_names: HashMap::new(),
            drives: Vec::new(),
            quick,
            notice,
            pending_select: Vec::new(),
            show_settings: false,
            last_ppp: 0.0,
            bench: args.bench_out.map(|out| Bench::new(out, startup_ms)),
            saved_settings: settings.clone(),
            settings,
            settings_dirty: None,
            persist,
            catalog,
            skin,
            skin_rev: 0,
            skin_watch,
            skin_dirty: None,
            show_skins: false,
            skin_list: None,
            applied_fonts: None,
            miller: Miller::default(),
            archive_view: None,
            integration: None,
        };
        // Copias temporales de comprimidos de hace más de un día: fuera, sin bloquear.
        let _ = std::thread::Builder::new().name("limpieza".into()).spawn(crate::archive_cache::clean_old);
        app.install_fonts(&cc.egui_ctx);
        app.tab.view = view_of(app.skin.skin.layout.default_view);
        app.skin_watch.set(app.skin.dir.as_deref());
        app.workers.refresh_drives();
        app.load_current(&cc.egui_ctx);
        app
    }

    /// Arranca la carga de lo que haya en la ubicación actual.
    fn load_current(&mut self, ctx: &egui::Context) {
        self.tab.selection.clear();
        self.tab.address_edit = None;
        self.tab.rename = None;
        self.tab.staging = None;
        self.dirty_since = None;
        let opts = ListOptions { show_hidden: self.show_hidden, ..Default::default() };
        // Clonamos la ubicación para no tener prestado `self.tab` mientras lo modificamos.
        match self.tab.location().clone() {
            Location::Path(path) => {
                // Al cambiar de carpeta se vacía la caja de búsqueda, como en Windows.
                self.tab.filter_text.clear();
                let (generation, cancel) = self.workers.list(path, opts);
                self.tab.listing = Listing::new(generation, cancel);
            }
            Location::Search { root, query } => {
                let (generation, cancel) = self.workers.search(root, query, self.show_hidden);
                self.tab.listing = Listing::new(generation, cancel);
            }
            Location::ThisPc => {
                self.tab.listing = Listing::empty();
                self.workers.refresh_drives();
            }
            Location::Home => self.tab.listing = Listing::empty(),
        }
        self.after_location_change(ctx);
    }

    /// Título de la ventana, carpeta vigilada y vista previa tras cambiar de sitio o de pestaña.
    fn after_location_change(&mut self, ctx: &egui::Context) {
        // Dentro de un comprimido, el título dice su nombre (no el de la carpeta temporal).
        let title = match (&self.archive_view, self.tab.location().as_path()) {
            (Some((archive, root)), Some(p)) if p == root.as_path() => archive.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            _ => self.tab.title(),
        };
        ctx.send_viewport_cmd(ViewportCommand::Title(format!("{title} — Rust Explorer")));
        self.watch.set(self.tab.location().as_path());
        self.preview = None;
    }

    /// Recarga "suave" de la carpeta visible: el listado nuevo se llena aparte y
    /// reemplaza al actual al terminar, conservando la selección por nombre (o
    /// seleccionando `select`, si se da). Ver `Staging`.
    fn soft_refresh(&mut self, select: Option<Vec<String>>, rename: Option<String>) {
        let Location::Path(path) = self.tab.location().clone() else { return };
        let (kept, focus) = self.tab.selection_names();
        let select = select.unwrap_or(kept);
        let opts = ListOptions { show_hidden: self.show_hidden, ..Default::default() };
        let (generation, cancel) = self.workers.list(path.clone(), opts);
        self.thumbs.forget_dir(&path);
        self.tab.staging = Some(Staging { listing: Listing::new(generation, cancel), select, focus, rename });
    }

    /// Recarga cuando la carpeta lleva 250 ms sin cambiar (los cambios llegan a
    /// ráfagas: copiar mil archivos son miles de avisos, pero una sola recarga).
    fn watch_tick(&mut self, ctx: &egui::Context) {
        let Some(t) = self.dirty_since else { return };
        let wait = Duration::from_millis(250);
        if t.elapsed() >= wait && self.tab.staging.is_none() {
            self.dirty_since = None;
            self.soft_refresh(None, None);
        } else {
            ctx.request_repaint_after(wait.saturating_sub(t.elapsed()).max(Duration::from_millis(20)));
        }
    }

    /// La pestaña (y si es su recarga suave) a la que pertenece un listado.
    fn tab_for(&mut self, generation: u64) -> Option<(&mut Tab, bool)> {
        std::iter::once(&mut self.tab).chain(self.tabs.iter_mut()).find_map(|t| {
            if t.listing.generation == generation && generation != 0 {
                Some((t, false))
            } else if t.staging.as_ref().is_some_and(|s| s.listing.generation == generation) {
                Some((t, true))
            } else {
                None
            }
        })
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        // `try_iter` no bloquea: recoge lo que haya ahora mismo y sigue.
        while let Ok(event) = self.workers.rx.try_recv() {
            match event {
                Event::Batch { generation, entries } => {
                    if let Some(l) = self.miller.listing_mut(generation) {
                        l.push_batch(entries, rx_core::SortSpec::default());
                        continue;
                    }
                    let is_active = self.tab.listing.generation == generation;
                    let Some((tab, staging)) = self.tab_for(generation) else { continue }; // ya nadie lo mira
                    let sort = tab.sort;
                    if staging {
                        if let Some(st) = &mut tab.staging {
                            st.listing.push_batch(entries, sort);
                        }
                    } else {
                        let from = tab.listing.entries.len();
                        tab.listing.push_batch(entries, sort);
                        if is_active {
                            self.apply_pending(from);
                        }
                    }
                }
                Event::Done { generation, elapsed, summary } => {
                    if let Some(l) = self.miller.listing_mut(generation) {
                        l.loading = false;
                        continue;
                    }
                    let Some((tab, staging)) = self.tab_for(generation) else { continue };
                    if staging {
                        if let Some(st) = &mut tab.staging {
                            st.listing.loading = false;
                            st.listing.hidden = summary.hidden_skipped;
                            st.listing.elapsed = Some(elapsed);
                        }
                        tab.finish_staging();
                    } else {
                        tab.listing.loading = false;
                        tab.listing.hidden = summary.hidden_skipped;
                        tab.listing.elapsed = Some(elapsed);
                        tab.scroll_to_focus = true;
                        self.pending_select.clear();
                        self.pending_rename = None;
                    }
                }
                Event::Failed { generation, error } => {
                    if let Some(l) = self.miller.listing_mut(generation) {
                        l.loading = false;
                        l.error = Some(error);
                        continue;
                    }
                    let Some((tab, staging)) = self.tab_for(generation) else { continue };
                    if staging {
                        // La carpeta desapareció o ya no se puede leer: lo mostramos.
                        tab.staging = None;
                        tab.listing = Listing::empty();
                    }
                    tab.listing.loading = false;
                    tab.listing.error = Some(error);
                }
                Event::SkinChanged(dir) => {
                    // Avisos atrasados de la skin anterior se ignoran.
                    if self.skin.dir.as_ref() == Some(&dir) {
                        self.skin_dirty.get_or_insert_with(Instant::now);
                    }
                }
                Event::FolderChanged(path) => {
                    if self.tab.location().as_path() == Some(path.as_path()) {
                        self.dirty_since.get_or_insert_with(Instant::now);
                    }
                }
                Event::Thumb { key, image } => self.thumbs.on_ready(ctx, key, image),
                Event::Preview { path, data } => {
                    if let Some((p, slot)) = &mut self.preview
                        && *p == path
                    {
                        *slot = Some(data);
                    }
                }
                Event::TypeName { ext, name } => {
                    self.type_names.insert(ext, name);
                }
                Event::Drives(d) => self.drives = d,
                Event::Notice(text) => self.notice = Some((text, Instant::now())),
                Event::JobProgress { id, progress } => self.jobs.on_progress(id, progress),
                Event::JobConflict { id, conflict, reply } => self.conflicts.push_back((id, conflict, reply)),
                Event::JobDone { id, result } => self.job_done(id, result, ctx),
                Event::DragOutDone(result) => {
                    self.release_pointer = true;
                    match result {
                        // La otra app ha movido los archivos: ya no están aquí.
                        Ok(rx_win::dragdrop::DragResult::Moved) => self.reload_keeping_selection(ctx),
                        Ok(_) => {}
                        Err(e) => self.notice = Some((format!("No se pudo arrastrar: {e}"), Instant::now())),
                    }
                }
            }
        }
    }

    fn apply(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::Navigate(loc) => {
                self.pending_select.clear();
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
                    let child = self.tab.location().as_path().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
                    self.tab.history.push(parent);
                    self.load_current(ctx);
                    self.pending_select = child.into_iter().collect();
                }
            }
            Action::Refresh => self.load_current(ctx),
            Action::Open(idx) => {
                let Some(dir) = self.tab.location().dir().map(|p| p.to_path_buf()) else { return };
                let entry = &self.tab.listing.entries[idx as usize];
                let path = dir.join(&*entry.name);
                if entry.is_dir() {
                    self.apply(Action::Navigate(Location::Path(path)), ctx);
                } else if crate::archive_cache::opens_inside(&entry.name) {
                    self.browse_archive(path, ctx);
                } else {
                    self.workers.open_file(path);
                }
            }

            // --- Operaciones de archivos: se encolan; la interfaz no espera ---
            Action::NewFolder => {
                if let Some(dir) = self.current_dir() {
                    self.jobs.submit(JobKind::CreateFolder { dir });
                }
            }
            Action::ToClipboard { cut } => {
                let paths = self.tab.selected_paths();
                if paths.is_empty() {
                    return;
                }
                let Some(hwnd) = self.hwnd else { return };
                match rx_win::clipboard::set_files(hwnd, &paths, cut) {
                    Ok(()) => {
                        let verb = if cut { "cortados" } else { "copiados" };
                        self.notify(format!("{} elementos {verb} al portapapeles", paths.len()));
                    }
                    Err(e) => self.notify(format!("No se pudo usar el portapapeles: {e}")),
                }
            }
            Action::Paste => {
                let Some(dir) = self.current_dir() else { return };
                // Leer el portapapeles es memoria compartida con otros programas, no
                // disco: es inmediato y se puede hacer en el hilo de la interfaz.
                match rx_win::clipboard::get_files() {
                    Some((sources, cut)) if !sources.is_empty() => {
                        let kind = if cut { TransferKind::Move } else { TransferKind::Copy };
                        self.jobs.submit(JobKind::Transfer { kind, sources, dest: dir });
                        // Como Windows: lo cortado solo se pega una vez.
                        if cut && let Some(hwnd) = self.hwnd {
                            rx_win::clipboard::clear(hwnd);
                        }
                    }
                    _ => self.notify("No hay archivos en el portapapeles".into()),
                }
            }
            Action::StartRename => {
                if self.current_dir().is_some()
                    && let Some(focus) = self.tab.selection.focus
                {
                    self.tab.start_rename(focus);
                }
            }
            Action::CommitRename { path, new_name } => {
                self.jobs.submit(JobKind::Rename { path, new_name });
            }
            Action::Delete { permanent } => {
                let paths = self.tab.selected_paths();
                if paths.is_empty() {
                    return;
                }
                if permanent {
                    self.confirm_delete = Some(paths);
                } else {
                    self.jobs.submit(JobKind::Recycle { paths });
                }
            }
            Action::Undo => match self.undo.pop() {
                Some(record) => {
                    self.jobs.submit(JobKind::Undo(record));
                }
                None => self.notify("Nada que deshacer".into()),
            },
            Action::Drop { sources, dest, kind } => {
                // Soltar en la misma carpeta de la que salen, moviendo: no hay nada que hacer.
                let all_here = sources.iter().all(|s| s.parent() == Some(dest.as_path()));
                if kind == TransferKind::Move && all_here {
                    return;
                }
                self.jobs.submit(JobKind::Transfer { kind, sources, dest });
            }
            Action::DragOut(paths) => self.workers.drag_out(paths),

            // --- Fase 3 ---
            Action::OpenInNewTab(path) => self.new_tab(Location::Path(path), false, ctx),
            Action::NewTab => {
                let here = self.tab.location().clone();
                self.new_tab(here, true, ctx);
            }
            Action::CloseTab(i) => self.close_tab(i, ctx),
            Action::SelectTab(i) => self.select_tab(i, ctx),
            Action::CycleTab(forward) => {
                let n = self.tabs.len();
                let next = if forward { (self.active + 1) % n } else { (self.active + n - 1) % n };
                self.select_tab(next, ctx);
            }
            Action::SetView(view) => {
                self.tab.view = view;
                self.tab.scroll_to_focus = true;
            }
            Action::ToggleHidden => {
                self.show_hidden = !self.show_hidden;
                let state = if self.show_hidden { "Se muestran" } else { "Se ocultan" };
                self.notify(format!("{state} los archivos ocultos"));
                match self.tab.location() {
                    Location::Path(_) => self.soft_refresh(None, None),
                    Location::Search { .. } => self.load_current(ctx),
                    _ => {}
                }
            }
            Action::TogglePreview => self.show_preview = !self.show_preview,
            Action::FocusSearch => self.focus_search = true,
            Action::SearchRecursive(query) => {
                let query = query.trim().to_string();
                if let Some(root) = self.tab.location().dir().map(|p| p.to_path_buf())
                    && !query.is_empty()
                {
                    self.tab.filter_text.clear();
                    self.apply(Action::Navigate(Location::Search { root, query }), ctx);
                }
            }
            Action::Reveal(path) => {
                if let (Some(dir), Some(name)) = (path.parent(), path.file_name()) {
                    let name = name.to_string_lossy().into_owned();
                    self.apply(Action::Navigate(Location::Path(dir.to_path_buf())), ctx);
                    self.pending_select = vec![name];
                }
            }
            Action::SetSkin(id) => match self.catalog.load(&id) {
                Ok(loaded) => {
                    self.apply_skin(loaded, true, ctx);
                    self.notify(format!("Skin: {}", self.skin.skin.meta.name));
                }
                Err(e) => self.notify(format!("No se pudo cargar la skin: {e}")),
            },
            Action::ToggleSkins => {
                self.show_skins = !self.show_skins;
                self.skin_list = None;
            }
            Action::RefreshSkins => self.skin_list = None,
            Action::OpenSkinsFolder => {
                if let Some(dir) = settings::user_skins_dir() {
                    match std::fs::create_dir_all(&dir) {
                        Ok(()) => self.workers.open_file(dir),
                        Err(e) => self.notify(format!("No se pudo crear {}: {e}", dir.display())),
                    }
                }
            }
            Action::Extract(archives) => {
                for archive in archives {
                    let dest = rx_core::archive::extract_dest(&archive);
                    self.jobs.submit(JobKind::Extract { archive, dest, browse: false });
                }
            }
            Action::CompressZip => {
                let Some(dir) = self.current_dir() else { return };
                let (names, _) = self.tab.selection_names();
                if names.is_empty() {
                    return;
                }
                // Nombre: el del elemento si es uno, el de la carpeta si son varios.
                let base = if names.len() == 1 {
                    let n = &names[0];
                    n.rsplit_once('.').filter(|(s, _)| !s.is_empty()).map_or(n.as_str(), |(s, _)| s).to_string()
                } else {
                    dir.file_name().map_or("Archivos".into(), |n| n.to_string_lossy().into_owned())
                };
                let dest = rx_core::ops::unique_path(&dir, &format!("{base}.zip"), rx_core::ops::NameStyle::Numbered);
                self.jobs.submit(JobKind::CompressZip { dir, names, dest });
            }
            Action::OpenWith(path) => {
                if let Some(hwnd) = self.hwnd
                    && let Err(e) = rx_win::shellmenu::open_with(hwnd, &path)
                {
                    self.notify(format!("Abrir con: {e}"));
                }
            }
            Action::Properties(paths) => {
                if let Some(hwnd) = self.hwnd
                    && let Err(e) = rx_win::shellmenu::properties(hwnd, &paths)
                {
                    self.notify(format!("Propiedades: {e}"));
                }
            }
            Action::ShellMenu(paths) => {
                let (Some(hwnd), Some(dir)) = (self.hwnd, self.current_dir()) else { return };
                match rx_win::shellmenu::context_menu(hwnd, &dir, &paths) {
                    Ok(rx_win::shellmenu::MenuOutcome::Rename) => self.apply(Action::StartRename, ctx),
                    Ok(rx_win::shellmenu::MenuOutcome::Done) => {}
                    Err(e) => self.notify(format!("Menú de Windows: {e}")),
                }
                // El menú es modal y Windows se queda el "soltar" del botón: lo devolvemos a egui.
                self.release_pointer = true;
            }
            Action::SetCompatRender(on) => {
                self.settings.compat_render = on;
                self.notify("Se aplicará la próxima vez que abras Rust Explorer".into());
            }
            Action::SetIntegration(which, on) => {
                let reg = rx_win::integration::Registry::default();
                let result = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| match which {
                    views::Integration::FolderMenu => reg.set_folder_menu(&exe, on),
                    views::Integration::DefaultFolders => reg.set_default_folders(&exe, on),
                    views::Integration::WinE => reg.set_win_e(&exe, on),
                });
                match result {
                    Ok(()) => self.notify(if on { "Integración activada".into() } else { "Integración quitada".into() }),
                    Err(e) => self.notify(format!("No se pudo cambiar: {e}")),
                }
                self.integration = None; // se vuelve a leer
            }
            Action::ResetAppearance => self.appearance = Appearance::from_skin(&self.skin.skin),
            Action::FilterChanged => {
                let (text, sort) = (self.tab.filter_text.clone(), self.tab.sort);
                self.tab.listing.set_filter(&text, sort);
                // La selección puede apuntar a filas ocultas por el filtro: fuera.
                let visible: std::collections::HashSet<u32> = self.tab.listing.order.iter().copied().collect();
                self.tab.selection.items.retain(|i| visible.contains(i));
                if self.tab.selection.focus.is_some_and(|f| !visible.contains(&f)) {
                    self.tab.selection.focus = None;
                }
            }
        }
    }


    /// El elemento con el foco y su ruta completa, si lo hay.
    fn focused(&self) -> Option<(PathBuf, &rx_core::Entry)> {
        focused_in(&self.tab)
    }

    /// Si el panel de vista previa está abierto y el foco cambió, pide los datos nuevos.
    fn update_preview_request(&mut self) {
        if !self.show_preview && self.layout_kind() != LayoutKind::Columnas {
            return;
        }
        let Some((path, entry)) = self.focused() else {
            self.preview = None;
            return;
        };
        if self.preview.as_ref().is_some_and(|(p, _)| *p == path) {
            return;
        }
        let (kind, is_dir) = (entry.kind, entry.is_dir());
        self.workers.preview(path.clone(), kind, is_dir);
        self.preview = Some((path, None));
    }

    /// Datos para el panel de vista previa. Es una función suelta (no un método)
    /// para poder usarla mientras otra parte de `self` (los iconos) está prestada.
    fn preview_target<'a>(
        tab: &'a Tab,
        type_names: &'a HashMap<Option<String>, String>,
        preview: &'a Option<(PathBuf, Option<PreviewData>)>,
    ) -> Option<views::preview::Target<'a>> {
        let (path, entry) = focused_in(tab)?;
        let key = if entry.is_dir() { None } else { entry.extension().map(str::to_lowercase) };
        let type_name = match type_names.get(&key) {
            Some(n) => n.clone(),
            None if entry.is_dir() => "Carpeta de archivos".into(),
            None => "Archivo".into(),
        };
        let data = preview.as_ref().filter(|(p, _)| *p == path).and_then(|(_, d)| d.as_ref());
        Some(views::preview::Target { path, entry, type_name, data })
    }

    /// Pone una skin. `reset_appearance`: material, tema y efectos vuelven a los de
    /// la skin (al elegirla); en la recarga en caliente solo si el TOML los cambió.
    fn apply_skin(&mut self, loaded: Loaded, reset_appearance: bool, ctx: &egui::Context) {
        let window_changed = Appearance::from_skin(&loaded.skin) != Appearance::from_skin(&self.skin.skin);
        let layout_changed = loaded.skin.layout != self.skin.skin.layout;
        self.skin = loaded;
        self.skin_rev += 1;
        if reset_appearance || window_changed {
            self.appearance = Appearance::from_skin(&self.skin.skin);
        }
        if reset_appearance || layout_changed {
            let layout = &self.skin.skin.layout;
            self.tab.view = view_of(layout.default_view);
            self.show_preview = layout.preview_pane;
            self.tab.scroll_to_focus = true;
        }
        self.miller = Miller::default();
        self.install_fonts(ctx);
        self.skin_watch.set(self.skin.dir.as_deref());
        self.skin_list = None;
    }

    /// Recarga en caliente: 150 ms después del último cambio en la carpeta de la
    /// skin. Si el TOML tiene un error se queda la skin anterior y se avisa.
    fn skin_tick(&mut self, ctx: &egui::Context) {
        let Some(t) = self.skin_dirty else { return };
        let wait = Duration::from_millis(150);
        if t.elapsed() < wait {
            ctx.request_repaint_after(wait - t.elapsed());
            return;
        }
        self.skin_dirty = None;
        match self.catalog.load(&self.skin.id) {
            Ok(loaded) => {
                if loaded.skin != self.skin.skin {
                    self.apply_skin(loaded, false, ctx);
                    self.notify("Skin recargada".into());
                }
            }
            Err(e) => self.notify(format!("La skin tiene un error y se mantiene la anterior. {e}")),
        }
    }

    /// Guarda los ajustes cuando llevan 1 s sin cambiar (mover el deslizador del
    /// tinte no escribe en disco 60 veces por segundo).
    fn settings_tick(&mut self, ctx: &egui::Context) {
        if !self.persist {
            return;
        }
        let skin_appearance = Appearance::from_skin(&self.skin.skin);
        self.settings.skin = self.skin.id.clone();
        self.settings.show_hidden = self.show_hidden;
        self.settings.appearance = (self.appearance != skin_appearance).then(|| self.appearance.into());
        if self.settings == self.saved_settings {
            self.settings_dirty = None;
            return;
        }
        let t = *self.settings_dirty.get_or_insert_with(Instant::now);
        let wait = Duration::from_secs(1);
        if t.elapsed() < wait {
            ctx.request_repaint_after(wait - t.elapsed());
            return;
        }
        self.settings_dirty = None;
        // Si no se puede guardar (disco lleno, sin permiso), la app sigue igual.
        let _ = settings::save(&self.settings);
        self.saved_settings = self.settings.clone();
    }

    fn layout_kind(&self) -> LayoutKind {
        self.skin.skin.layout.kind
    }

    /// En la distribución "columnas", carga la carpeta superior y la del elemento
    /// con el foco (si es una carpeta) cuando cambian.
    fn miller_sync(&mut self) {
        let Location::Path(dir) = self.tab.location() else {
            self.miller = Miller::default();
            return;
        };
        let opts = ListOptions { show_hidden: self.show_hidden, ..Default::default() };
        let want_parent = dir.parent().map(|p| p.to_path_buf());
        let want_child = focused_in(&self.tab).filter(|(_, e)| e.is_dir()).map(|(p, _)| p);
        for (slot, want) in [(&mut self.miller.parent, want_parent), (&mut self.miller.child, want_child)] {
            if slot.as_ref().map(|c| &c.path) == want.as_ref() {
                continue;
            }
            // Reemplazar la columna suelta el listado anterior, que cancela su hilo.
            *slot = want.map(|path| {
                let (generation, cancel) = self.workers.list(path.clone(), opts.clone());
                Column { path, listing: Listing::new(generation, cancel) }
            });
        }
    }

    /// Fuentes de la skin: el primer archivo de cada lista que exista.
    ///
    /// No las incluimos en el ejecutable: Segoe UI, Cascadia o Georgia son de
    /// Microsoft y no se pueden redistribuir, pero sí usar las que ya trae
    /// Windows. Leer ~1 MB al arrancar cuesta ~1 ms con el archivo en caché. Las
    /// fuentes por defecto de egui quedan detrás como respaldo para los símbolos
    /// que falten.
    fn install_fonts(&mut self, ctx: &egui::Context) {
        let f = &self.skin.skin.fonts;
        let key = (f.ui.clone(), f.mono.clone(), self.skin.dir.clone());
        if self.applied_fonts.as_ref() == Some(&key) {
            return;
        }
        let windows = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into()).join("Fonts");
        let read = |list: &[String]| {
            list.iter().find_map(|name| {
                // Nombre suelto: carpeta de fuentes de Windows. Con barras: relativa a la skin.
                let path = if name.contains(['/', '\\']) {
                    self.skin.dir.as_ref()?.join(name)
                } else {
                    windows.join(name)
                };
                std::fs::read(path).ok()
            })
        };
        let mut fonts = egui::FontDefinitions::default();
        for (id, list, family) in
            [("skin-ui", &f.ui, egui::FontFamily::Proportional), ("skin-mono", &f.mono, egui::FontFamily::Monospace)]
        {
            if let Some(bytes) = read(list) {
                fonts.font_data.insert(id.into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
                if let Some(chain) = fonts.families.get_mut(&family) {
                    chain.insert(0, id.into());
                }
            }
        }
        ctx.set_fonts(fonts);
        self.applied_fonts = Some(key);
    }

    /// Abre un comprimido "por dentro": lo extrae en una carpeta temporal (o usa
    /// la que ya hay) y navega a ella. Ver `archive_cache`.
    fn browse_archive(&mut self, archive: PathBuf, ctx: &egui::Context) {
        let dir = crate::archive_cache::dir_for(&archive);
        if crate::archive_cache::is_ready(&dir) {
            self.archive_view = Some((archive, dir.clone()));
            self.apply(Action::Navigate(Location::Path(dir)), ctx);
        } else {
            // Una copia a medias (se cortó antes) se rehace desde cero.
            let _ = std::fs::remove_dir_all(&dir);
            self.jobs.submit(JobKind::Extract { archive, dest: dir, browse: true });
        }
    }

    fn current_dir(&self) -> Option<PathBuf> {
        self.tab.location().as_path().map(|p| p.to_path_buf())
    }

    fn notify(&mut self, text: String) {
        self.notice = Some((text, Instant::now()));
    }

    /// Tras un lote nuevo del listado: selecciona lo pendiente y arranca el
    /// renombrado de una carpeta recién creada.
    fn apply_pending(&mut self, from: usize) {
        if self.pending_select.is_empty() && self.pending_rename.is_none() {
            return;
        }
        let mut found = Vec::new();
        let mut rename = None;
        for (i, e) in self.tab.listing.entries[from..].iter().enumerate() {
            let idx = (from + i) as u32;
            if let Some(pos) = self.pending_select.iter().position(|n| **n == *e.name) {
                self.pending_select.swap_remove(pos);
                found.push(idx);
            }
            if self.pending_rename.as_deref() == Some(&*e.name) {
                rename = Some(idx);
            }
        }
        let sel = &mut self.tab.selection;
        for idx in found {
            sel.items.insert(idx);
            sel.focus = Some(idx);
            sel.anchor.get_or_insert(idx);
            self.tab.scroll_to_focus = true;
        }
        if let Some(idx) = rename {
            self.pending_rename = None;
            self.tab.start_rename(idx);
        }
    }

    /// Vuelve a leer la carpeta actual conservando lo seleccionado.
    fn reload_keeping_selection(&mut self, _ctx: &egui::Context) {
        self.soft_refresh(None, None);
    }

    /// Abre una pestaña nueva en `loc`, a la derecha de la actual.
    fn new_tab(&mut self, loc: Location, activate: bool, ctx: &egui::Context) {
        let mut tab = Tab::new(loc);
        tab.view = self.tab.view;
        tab.sort = self.tab.sort;
        let pos = self.active + 1;
        self.tabs.insert(pos, tab);
        if activate {
            self.select_tab(pos, ctx);
        } else {
            // Una pestaña en segundo plano se lista cuando se muestre por primera vez.
            self.notify("Abierta en una pestaña nueva".into());
        }
    }

    /// Cambia de pestaña con el intercambio descrito en `tabs`.
    fn select_tab(&mut self, i: usize, ctx: &egui::Context) {
        if i == self.active || i >= self.tabs.len() {
            return;
        }
        // 1. La pestaña visible vuelve a su sitio; 2. sacamos la nueva de su sitio.
        std::mem::swap(&mut self.tab, &mut self.tabs[self.active]);
        std::mem::swap(&mut self.tab, &mut self.tabs[i]);
        self.active = i;
        self.tab.rename = None;
        self.after_location_change(ctx);
        // Si nunca se cargó, se carga; si ya tenía datos, se refresca sin parpadeo
        // (pudo cambiar mientras no se miraba: solo vigilamos la pestaña visible).
        let never_loaded = self.tab.listing.generation == 0 && matches!(self.tab.location(), Location::Path(_) | Location::Search { .. });
        if never_loaded {
            self.load_current(ctx);
        } else {
            self.soft_refresh(None, None);
        }
    }

    fn close_tab(&mut self, i: usize, ctx: &egui::Context) {
        if self.tabs.len() <= 1 || i >= self.tabs.len() {
            return;
        }
        if i == self.active {
            // Pasamos a la vecina y luego quitamos la que estaba visible.
            let next = if i + 1 < self.tabs.len() { i + 1 } else { i - 1 };
            self.select_tab(next, ctx);
        }
        // Quitar la pestaña libera su listado (y cancela su hilo si seguía listando).
        self.tabs.remove(i);
        if self.active > i {
            self.active -= 1;
        }
    }

    /// Una operación ha terminado: deshacer, avisos y recargar la vista.
    fn job_done(&mut self, id: u64, result: JobResult, ctx: &egui::Context) {
        self.jobs.on_done(id);
        // Si quedaba un conflicto de este trabajo (p. ej. se canceló), ya no hace falta.
        self.conflicts.retain(|(job, ..)| *job != id);
        if let Some(record) = result.undo {
            self.undo.push(record);
        }
        if let Some((archive, dir)) = result.browse {
            self.archive_view = Some((archive, dir.clone()));
            self.apply(Action::Navigate(Location::Path(dir)), ctx);
            return;
        }
        if result.cancelled {
            self.notify("Operación cancelada".into());
        } else if let Some(summary) = result.summary {
            self.notify(summary);
        }
        if !result.errors.is_empty() {
            self.op_errors = Some(result.errors);
        }

        // La vigilancia en vivo también recargaría, pero aquí sabemos QUÉ hay que
        // seleccionar (lo pegado, lo renombrado) o renombrar (la carpeta nueva).
        let _ = ctx;
        let Some(dir) = self.current_dir() else { return };
        let here = |p: &PathBuf| p.parent() == Some(dir.as_path());
        let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned());
        let select: Vec<String> = result.select.iter().filter(|p| here(p)).filter_map(name).collect();
        let rename = result.start_rename.as_ref().filter(|p| here(p)).and_then(name);
        let select = if select.is_empty() { None } else { Some(select) };
        self.soft_refresh(select, rename);
    }

    /// Atajos de teclado. Solo si ningún campo de texto tiene el foco.
    /// `was_typing`: había un campo de texto activo al empezar el fotograma. Si el
    /// Intro o el Esc de este fotograma cerró ese campo (confirmar un nombre, ir a una
    /// dirección), la tecla ya está usada y no debe abrir ni deseleccionar nada.
    fn keyboard(&mut self, ctx: &egui::Context, was_typing: bool, actions: &mut Vec<Action>) {
        // Botones laterales del ratón (atrás / adelante), aunque haya un campo activo.
        ctx.input(|i| {
            if i.pointer.button_pressed(PointerButton::Extra1) {
                actions.push(Action::Back);
            }
            if i.pointer.button_pressed(PointerButton::Extra2) {
                actions.push(Action::Forward);
            }
        });
        if was_typing || ctx.egui_wants_keyboard_input() {
            return;
        }
        let vim = self.skin.skin.keys.preset == KeyPreset::Vim;
        // Con teclas de Vim las letras son órdenes, no "escribir para saltar".
        let typed: Vec<char> = if vim {
            ctx.input(|i| {
                if i.modifiers.command || i.modifiers.alt {
                    return Vec::new();
                }
                i.events.iter().filter_map(|e| if let egui::Event::Text(t) = e { Some(t.chars()) } else { None }).flatten().collect()
            })
        } else {
            self.typeahead(ctx);
            Vec::new()
        };
        let tab = &mut self.tab;
        let rows = tab.listing.order.len();
        // En las cuadrículas, arriba/abajo saltan una fila entera de elementos.
        let cols = if tab.view == ViewMode::Details { 1 } else { tab.grid_cols.max(1) };
        let (m, keys) = ctx.input(|i| {
            let keys: Vec<Key> = [
                Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::Home, Key::End,
                Key::PageUp, Key::PageDown, Key::Enter, Key::Backspace, Key::F5, Key::F4,
                Key::L, Key::D, Key::A, Key::Escape, Key::F2, Key::Delete, Key::C, Key::X, Key::V,
                Key::Z, Key::N, Key::F, Key::E, Key::F3, Key::T, Key::W, Key::Tab, Key::H, Key::P,
                Key::Num2, Key::Num5, Key::Num6,
            ]
            .into_iter()
            .filter(|&k| i.key_pressed(k))
            .collect();
            (i.modifiers, keys)
        });
        let mut keys = keys;
        // Teclas de Vim (skin "Columnas"). Se leen como texto, no como teclas, para
        // que `/` y `:` funcionen igual con cualquier distribución de teclado.
        for ch in typed {
            match ch {
                'j' => keys.push(Key::ArrowDown),
                'k' => keys.push(Key::ArrowUp),
                'g' => keys.push(Key::Home),
                'G' => keys.push(Key::End),
                'h' => actions.push(Action::Up),
                'l' => {
                    if let Some(f) = tab.selection.focus
                        && tab.listing.entries.get(f as usize).is_some_and(|e| e.is_dir())
                    {
                        actions.push(Action::Open(f));
                    }
                }
                '/' => actions.push(Action::FocusSearch),
                ':' => tab.address_edit = Some(address_text(tab.location())),
                _ => {}
            }
        }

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
                Key::F2 => actions.push(Action::StartRename),
                Key::Delete => actions.push(Action::Delete { permanent: m.shift }),
                Key::C if m.command => actions.push(Action::ToClipboard { cut: false }),
                Key::X if m.command => actions.push(Action::ToClipboard { cut: true }),
                Key::V if m.command => actions.push(Action::Paste),
                Key::Z if m.command => actions.push(Action::Undo),
                Key::N if m.command && m.shift => actions.push(Action::NewFolder),
                Key::F | Key::E if m.command => actions.push(Action::FocusSearch),
                Key::F3 => actions.push(Action::FocusSearch),
                Key::T if m.command => actions.push(Action::NewTab),
                Key::W if m.command => actions.push(Action::CloseTab(self.active)),
                Key::Tab if m.ctrl => actions.push(Action::CycleTab(!m.shift)),
                Key::H if m.command => actions.push(Action::ToggleHidden),
                Key::P if m.alt => actions.push(Action::TogglePreview),
                // Los mismos atajos que el Explorador para cambiar de vista.
                Key::Num2 if m.command && m.shift => actions.push(Action::SetView(ViewMode::Icons)),
                Key::Num5 if m.command && m.shift => actions.push(Action::SetView(ViewMode::List)),
                Key::Num6 if m.command && m.shift => actions.push(Action::SetView(ViewMode::Details)),
                Key::Enter => {
                    if let Some(f) = tab.selection.focus {
                        actions.push(Action::Open(f));
                    }
                }
                Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::PageUp | Key::PageDown | Key::ArrowLeft | Key::ArrowRight
                    if rows > 0 && !m.alt && (cols > 1 || !matches!(key, Key::ArrowLeft | Key::ArrowRight)) =>
                {
                    let current = tab.selection.focus.and_then(|f| tab.listing.row_of(f));
                    let page = 15 * cols;
                    let target = match (key, current) {
                        (Key::Home, _) => 0,
                        (Key::End, _) => rows - 1,
                        (_, None) => 0,
                        (Key::ArrowUp, Some(r)) => r.saturating_sub(cols),
                        (Key::ArrowDown, Some(r)) => (r + cols).min(rows - 1),
                        (Key::ArrowLeft, Some(r)) => r.saturating_sub(1),
                        (Key::ArrowRight, Some(r)) => (r + 1).min(rows - 1),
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

    /// Escribir con la lista activa salta al primer elemento cuyo nombre empieza
    /// por lo escrito (como en el Explorador). Tras 1 s sin teclear, se empieza de nuevo.
    fn typeahead(&mut self, ctx: &egui::Context) {
        let typed: String = ctx.input(|i| {
            if i.modifiers.command || i.modifiers.alt {
                return String::new();
            }
            i.events.iter().filter_map(|e| if let egui::Event::Text(t) = e { Some(t.as_str()) } else { None }).collect()
        });
        if typed.is_empty() || typed.trim().is_empty() && self.typeahead.0.is_empty() {
            return;
        }
        if self.typeahead.1.elapsed() > Duration::from_secs(1) {
            self.typeahead.0.clear();
        }
        self.typeahead.0.push_str(&typed.to_lowercase());
        self.typeahead.1 = Instant::now();
        let prefix = self.typeahead.0.clone();
        let tab = &mut self.tab;
        let hit = tab.listing.order.iter().copied().find(|&i| tab.listing.entries[i as usize].name.to_lowercase().starts_with(&prefix));
        if let Some(idx) = hit {
            tab.selection.select_only(idx);
            tab.scroll_to_focus = true;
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
        if self.applied_style != Some((dark, a.animations, self.skin_rev)) {
            self.palette = Palette::from_skin(&self.skin.skin, dark);
            ctx.set_theme(if dark { ThemePreference::Dark } else { ThemePreference::Light });
            let visuals = theme::visuals(dark, &self.palette);
            ctx.set_visuals_of(if dark { Theme::Dark } else { Theme::Light }, visuals);
            ctx.all_styles_mut(|s| {
                // Animaciones de menos de 150 ms, o ninguna.
                let ms = self.skin.skin.effects.animation_ms.min(150) as f32;
                s.animation_time = if a.animations { ms / 1000.0 } else { 0.0 };
                s.spacing.button_padding = egui::vec2(8.0, 4.0);
            });
            self.icons.clear();
            self.applied_style = Some((dark, a.animations, self.skin_rev));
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

    /// Diálogos modales: un conflicto (de uno en uno), la confirmación de borrado
    /// definitivo y la lista de errores.
    fn dialogs(&mut self, ctx: &egui::Context) {
        let g = Ui2 { icons: &mut self.icons, palette: &self.palette, show_hidden: self.show_hidden };
        if let Some((id, conflict, reply)) = self.conflicts.front() {
            let title = self.jobs.views.iter().find(|v| v.id == *id).map(|v| v.title.clone()).unwrap_or_default();
            if let Some(answer) = views::dialogs::conflict(ctx, &g, conflict, &mut self.conflict_apply_all, &title) {
                // Si el trabajo ya terminó (cancelado), nadie escucha: no pasa nada.
                let _ = reply.send(answer);
                self.conflicts.pop_front();
                self.conflict_apply_all = false;
            }
        } else if let Some(paths) = &self.confirm_delete {
            if let Some(confirmed) = views::dialogs::confirm_permanent_delete(ctx, &g, paths) {
                let paths = self.confirm_delete.take().unwrap_or_default();
                if confirmed {
                    self.jobs.submit(JobKind::DeletePermanently { paths });
                }
            }
        } else if let Some(list) = &self.op_errors
            && views::dialogs::errors(ctx, &g, "Algunos elementos no se pudieron procesar", list)
        {
            self.op_errors = None;
        }
    }

    /// Arrastrar y soltar con otras aplicaciones.
    fn external_drag_and_drop(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        // 1. Archivos soltados desde otra app (Explorador, escritorio…) → carpeta actual.
        //    Regla de Windows: mismo disco = mover, otro disco = copiar.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty()
            && let Some(dir) = self.current_dir()
        {
            let kind = views::drop_kind(&dropped, &dir, egui::Modifiers::NONE);
            actions.push(Action::Drop { sources: dropped, dest: dir, kind });
        }

        // 2. Arrastre desde nuestra lista que sale de la ventana → se lo pasamos a
        //    Windows (OLE) para que otra app pueda recibirlo.
        if let Some(payload) = egui::DragAndDrop::payload::<DragPayload>(ctx) {
            let outside = ctx.input(|i| {
                let screen = i.content_rect();
                i.pointer.primary_down() && i.pointer.latest_pos().is_none_or(|p| !screen.contains(p))
            });
            if outside {
                egui::DragAndDrop::clear_payload(ctx);
                actions.push(Action::DragOut(payload.0.clone()));
            }
        }
    }
}

impl eframe::App for ExplorerApp {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let was_typing = ctx.egui_wants_keyboard_input();
        self.drain_events(&ctx);
        self.sync_appearance(&ctx, frame);
        if self.hwnd.is_none() {
            self.hwnd = rx_win::hwnd_of(frame);
        }

        // Fondo: el tinte sobre el material. Con "Sólido" el tinte es opaco.
        let opacity = if self.appearance.material == Material::Solid { 1.0 } else { self.appearance.tint_opacity };
        ui.painter().rect_filled(ui.max_rect(), 0, self.palette.tint.gamma_multiply(opacity));

        self.thumbs.next_frame();
        self.watch_tick(&ctx);
        self.update_preview_request();
        self.skin_tick(&ctx);
        self.settings_tick(&ctx);
        // Distribución de la skin. "minimal" quita panel lateral y barra de comandos.
        let layout = self.skin.skin.layout.clone();
        let columns = layout.kind == LayoutKind::Columnas;
        let minimal = layout.kind == LayoutKind::Minimal;
        if columns {
            self.miller_sync();
        } else {
            self.miller = Miller::default();
        }

        let mut actions = Vec::new();
        let mut visible_rows = 0;
        let palette = self.palette;
        let mut g = Ui2 { icons: &mut self.icons, palette: &palette, show_hidden: self.show_hidden };

        // Pestañas: solo se muestra la tira si hay más de una (menos ruido).
        if self.tabs.len() > 1 {
            let titles: Vec<String> =
                (0..self.tabs.len()).map(|i| if i == self.active { self.tab.title() } else { self.tabs[i].title() }).collect();
            egui::Panel::top("tabs").frame(Frame::NONE.inner_margin(Margin { left: 8, right: 8, top: 6, bottom: 0 })).show(ui, |ui| {
                match views::tabs::show(ui, &mut g, &titles, self.active) {
                    Some(views::tabs::TabAction::Select(i)) => actions.push(Action::SelectTab(i)),
                    Some(views::tabs::TabAction::Close(i)) => actions.push(Action::CloseTab(i)),
                    Some(views::tabs::TabAction::New) => actions.push(Action::NewTab),
                    None => {}
                }
            });
        }

        egui::Panel::top("toolbar")
            .frame(Frame::NONE.inner_margin(Margin::symmetric(8, 6)))
            .show(ui, |ui| {
                views::toolbar::show(ui, &mut g, &mut self.tab, &self.drives, &mut self.show_settings, &mut self.focus_search, &mut actions);
            });

        let in_folder = matches!(self.tab.location(), Location::Path(_));
        let enabled = views::commands::Enabled {
            in_folder,
            has_selection: !self.tab.selection.items.is_empty(),
            single_selection: self.tab.selection.focus.is_some(),
            can_undo: !self.undo.is_empty(),
            undo_hint: self.undo.peek().map(|r| r.describe()).unwrap_or_default(),
            view: self.tab.view,
            show_hidden: self.show_hidden,
            show_preview: self.show_preview,
        };
        if layout.command_bar && !minimal {
            egui::Panel::top("commands")
                .frame(Frame::NONE.inner_margin(Margin { left: 8, right: 8, top: 0, bottom: 6 }))
                .show(ui, |ui| views::commands::show(ui, &mut g, &enabled, &mut actions));
        }

        if layout.status_bar {
            egui::Panel::bottom("status")
                .frame(Frame::NONE.inner_margin(Margin::symmetric(14, 4)))
                .show(ui, |ui| {
                    let notice = self.notice.as_ref().map(|n| n.0.as_str());
                    views::status::show(ui, &g, &self.tab, notice);
                });
        }

        if !self.jobs.views.is_empty() {
            egui::Panel::bottom("jobs")
                .frame(Frame::NONE.inner_margin(Margin::symmetric(14, 6)).fill(palette.panel))
                .show(ui, |ui| views::dialogs::jobs_panel(ui, &mut g, &self.jobs.views));
        }

        if layout.sidebar && !minimal {
            egui::Panel::left("sidebar")
            .resizable(true)
            .default_size(layout.sidebar_width.clamp(160.0, 420.0))
            .size_range(160.0..=420.0)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(8, 0)).fill(palette.panel))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    views::sidebar::show(ui, &mut g, self.tab.location(), &self.quick, &self.drives, &mut actions);
                });
            });
        }

        if self.show_preview && !columns {
            egui::Panel::right("preview")
                .resizable(true)
                .default_size(300.0)
                .size_range(200.0..=640.0)
                .frame(Frame::NONE.inner_margin(Margin::symmetric(12, 4)).fill(palette.panel))
                .show(ui, |ui| {
                    let target = Self::preview_target(&self.tab, &self.type_names, &self.preview);
                    views::preview::show(ui, &mut g, &mut self.thumbs, target);
                });
        }

        // Aviso al ver un comprimido por dentro.
        if let Some((archive, root)) = &self.archive_view
            && self.tab.location().as_path().is_some_and(|p| p.starts_with(root))
        {
                let name = archive.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let archive = archive.clone();
                egui::Panel::top("archive-banner")
                    .frame(Frame::NONE.inner_margin(Margin::symmetric(12, 6)).fill(palette.selection))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new(format!("Contenido de «{name}»")).strong());
                            ui.label(
                                egui::RichText::new("Es una copia temporal: lo que cambies aquí no se guarda en el archivo comprimido.")
                                    .color(palette.text_dim),
                            );
                            if ui.button("Extraer todo").clicked() {
                                actions.push(Action::Extract(vec![archive.clone()]));
                            }
                        });
                    });
        }

        egui::CentralPanel::no_frame().show(ui, |ui| {
            // Archivos que otra app arrastra sobre la ventana: marco de color.
            if in_folder && ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                ui.painter().rect_stroke(ui.max_rect().shrink(2.0), 6, egui::Stroke::new(2.0, palette.accent), egui::StrokeKind::Inside);
            }
            let content = Frame::NONE.inner_margin(Margin { left: 8, right: 4, top: 4, bottom: 0 });
            content.show(ui, |ui| match self.tab.location().clone() {
                Location::Home => views::places::home(ui, &mut g, &self.quick, &self.drives, &mut actions),
                Location::ThisPc => views::places::this_pc(ui, &mut g, &self.drives, &mut actions),
                Location::Path(dir) if columns && self.tab.listing.error.is_none() => {
                    use views::miller::{column, in_rect, pick, split};
                    let [left, mid, right] = split(ui, &g);
                    if let Some(col) = &self.miller.parent {
                        let current = dir.file_name().map(|n| n.to_string_lossy().into_owned());
                        let picked = in_rect(ui, left, |ui| column(ui, &mut g, &col.listing, current.as_deref(), "m-parent"));
                        if let Some(name) = picked {
                            actions.push(pick(&col.path, &name, &col.listing));
                        }
                    }
                    visible_rows = in_rect(ui, mid, |ui| views::grid::show(ui, &mut g, &mut self.tab, &mut self.thumbs, true, &mut actions));
                    if let Some(col) = &self.miller.child {
                        let picked = in_rect(ui, right, |ui| column(ui, &mut g, &col.listing, None, "m-child"));
                        if let Some(name) = picked {
                            actions.push(pick(&col.path, &name, &col.listing));
                        }
                    } else {
                        in_rect(ui, right, |ui| {
                            let target = Self::preview_target(&self.tab, &self.type_names, &self.preview);
                            views::preview::show(ui, &mut g, &mut self.thumbs, target);
                        });
                    }
                }
                Location::Path(_) | Location::Search { .. } => {
                    if let Some(err) = &self.tab.listing.error {
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| ui.label(egui::RichText::new(err).size(15.0).color(palette.text_dim)));
                    } else {
                        visible_rows = match self.tab.view {
                            ViewMode::Details => {
                                views::details::show(ui, &mut g, &mut self.tab, &self.type_names, &mut self.workers, &mut actions).visible_rows
                            }
                            ViewMode::List | ViewMode::Icons => views::grid::show(ui, &mut g, &mut self.tab, &mut self.thumbs, false, &mut actions),
                        };
                        let searching = matches!(self.tab.location(), Location::Search { .. });
                        let filtered = !self.tab.filter_text.trim().is_empty();
                        if !self.tab.listing.loading && self.tab.listing.order.is_empty() {
                            let msg = if searching || filtered {
                                "No hay elementos que coincidan con la búsqueda."
                            } else {
                                "Esta carpeta está vacía."
                            };
                            let r = ui.max_rect();
                            ui.painter().text(
                                egui::pos2(r.center().x, r.top() + 80.0),
                                egui::Align2::CENTER_CENTER,
                                msg,
                                egui::FontId::proportional(14.0),
                                palette.text_dim,
                            );
                        }
                    }
                }
            });
        });

        if !self.show_settings {
            self.integration = None;
        }
        if self.show_settings {
            // Leer el registro es rápido (memoria del sistema), y solo se hace al abrir la ventana.
            let integration = *self.integration.get_or_insert_with(|| rx_win::integration::Registry::default().status());
            views::settings::show(&ctx, &mut self.show_settings, &mut self.appearance, &self.skin.skin.meta.name, Some(integration), self.settings.compat_render, &mut actions);
        }
        if self.show_skins {
            let dark = self.applied_style.is_none_or(|s| s.0);
            let list = self.skin_list.get_or_insert_with(|| self.catalog.list());
            views::skins::show(&ctx, &mut self.show_skins, list, &self.skin.id, dark, &palette, &mut actions);
        }
        self.dialogs(&ctx);
        self.external_drag_and_drop(&ctx, &mut actions);

        self.keyboard(&ctx, was_typing, &mut actions);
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

        if self.appearance.crt {
            theme::paint_crt(&ctx, &self.skin.skin.effects.crt);
        }

        if let Some(bench) = &mut self.bench {
            let done = !self.tab.listing.loading;
            if bench.on_frame(&ctx, visible_rows, done, self.tab.listing.entries.len()) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// Se ejecuta antes de que egui procese la entrada de cada fotograma.
    ///
    /// Como desactivamos los atajos de portapapeles de egui (ver `main.rs`), aquí
    /// los devolvemos **solo cuando se está escribiendo** (barra de direcciones,
    /// renombrar): Ctrl+C/X/V copian y pegan texto. Con la lista activa, esas
    /// teclas llegan tal cual a `keyboard()` y copian archivos.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if std::mem::take(&mut self.release_pointer) {
            // Tras arrastrar hacia otra app, el "soltar" se lo quedó Windows.
            if let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) {
                raw.events.push(egui::Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: ctx.input(|i| i.modifiers),
                });
            }
        }
        if !ctx.egui_wants_keyboard_input() {
            return;
        }
        for event in &mut raw.events {
            if let egui::Event::Key { key, pressed: true, modifiers, .. } = event
                && modifiers.command
            {
                match key {
                    Key::C => *event = egui::Event::Copy,
                    Key::X => *event = egui::Event::Cut,
                    Key::V => {
                        if let Some(text) = rx_win::clipboard::get_text() {
                            *event = egui::Event::Paste(text.replace("\r\n", "\n"));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Color con el que se limpia la ventana antes de dibujar. Transparente para
    /// que se vea el material de DWM; con "Sólido" no importa porque pintamos encima.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }
}

/// El elemento con el foco de una pestaña y su ruta completa.
fn focused_in(tab: &Tab) -> Option<(PathBuf, &rx_core::Entry)> {
    let dir = tab.location().dir()?;
    let idx = tab.selection.focus?;
    let entry = tab.listing.entries.get(idx as usize)?;
    Some((dir.join(&*entry.name), entry))
}

fn address_text(loc: &Location) -> String {
    match loc {
        Location::Path(p) => p.display().to_string(),
        _ => String::new(),
    }
}


/// Vista inicial que pide la skin.
fn view_of(v: DefaultView) -> ViewMode {
    match v {
        DefaultView::Detalles => ViewMode::Details,
        DefaultView::Lista => ViewMode::List,
        DefaultView::Iconos => ViewMode::Icons,
    }
}
