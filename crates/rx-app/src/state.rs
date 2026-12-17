//! Estado de una pestaña: dónde está, qué contiene y qué hay seleccionado.
//!
//! Cada pestaña tiene su propio historial, listado, selección, orden y vista.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rx_core::search::Query;

use rx_core::nav::{History, Location};
use rx_core::sort::{merge_new, sort_indices};
use rx_core::{Entry, SortKey, SortSpec};

/// El contenido de la carpeta actual.
pub struct Listing {
    /// Generación del listado (ver `workers.rs`). Lotes de otra generación se ignoran.
    pub generation: u64,
    /// Entradas en el orden en que llegaron. Nunca se reordenan ni se borran,
    /// así que un índice de entrada es estable mientras dure el listado.
    pub entries: Vec<Entry>,
    /// Orden de visualización: `order[fila] = índice de entrada`.
    pub order: Vec<u32>,
    pub loading: bool,
    pub error: Option<String>,
    /// Archivos ocultos que no se muestran (la Fase 3 añadirá el interruptor).
    pub hidden: usize,
    pub elapsed: Option<Duration>,
    pub total_bytes: u64,
    /// Interruptor de cancelación del hilo que rellena este listado.
    pub cancel: Arc<AtomicBool>,
    /// Filtro instantáneo por nombre (caja de búsqueda). Vacío = todo.
    filter: Query,
}

/// Al descartar un listado (navegar a otro sitio, cerrar la pestaña…) avisamos a
/// su hilo para que deje de leer: nadie va a mirar ya esos resultados.
impl Drop for Listing {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Listing {
    pub fn new(generation: u64, cancel: Arc<AtomicBool>) -> Self {
        let mut l = Self::bare(generation);
        l.cancel = cancel;
        l
    }

    fn bare(generation: u64) -> Self {
        Self {
            generation,
            entries: Vec::new(),
            order: Vec::new(),
            loading: true,
            error: None,
            hidden: 0,
            elapsed: None,
            total_bytes: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            filter: Query::default(),
        }
    }

    pub fn empty() -> Self {
        let mut l = Self::bare(0);
        l.loading = false;
        l
    }

    /// Añade un lote y lo coloca en su sitio sin reordenar todo (fusión O(n)).
    pub fn push_batch(&mut self, batch: Vec<Entry>, sort: SortSpec) {
        let from = self.entries.len();
        self.total_bytes += batch.iter().map(|e| e.size).sum::<u64>();
        self.entries.extend(batch);
        if self.filter.is_empty() {
            merge_new(&self.entries, &mut self.order, from, sort);
        } else {
            // Con filtro, añadimos solo lo que coincide y reordenamos (el filtro
            // suele dejar pocas filas, así que es barato).
            let filter = &self.filter;
            let new = (from..self.entries.len()).filter(|&i| filter.matches(&self.entries[i].name)).map(|i| i as u32);
            self.order.extend(new);
            sort_indices(&self.entries, &mut self.order, sort);
        }
    }

    /// Cambia el filtro instantáneo y recalcula qué filas se ven.
    pub fn set_filter(&mut self, text: &str, sort: SortSpec) {
        let query = Query::new(text);
        if query == self.filter {
            return;
        }
        self.filter = query;
        let filter = &self.filter;
        self.order = (0..self.entries.len() as u32).filter(|&i| filter.matches(&self.entries[i as usize].name)).collect();
        sort_indices(&self.entries, &mut self.order, sort);
    }

    /// Índice de la entrada con ese nombre (para recuperar la selección tras recargar).
    pub fn find(&self, name: &str) -> Option<u32> {
        self.entries.iter().position(|e| &*e.name == name).map(|i| i as u32)
    }

    pub fn resort(&mut self, sort: SortSpec) {
        sort_indices(&self.entries, &mut self.order, sort);
    }

    /// Fila en la que se muestra una entrada. O(n), pero solo se usa al mover el
    /// foco con el teclado: con 50.000 filas son unos microsegundos.
    pub fn row_of(&self, entry: u32) -> Option<usize> {
        self.order.iter().position(|&i| i == entry)
    }
}

/// Selección múltiple como en el Explorador.
#[derive(Default)]
pub struct Selection {
    /// Entradas seleccionadas (índices de entrada, no de fila: sobreviven a reordenar).
    pub items: HashSet<u32>,
    /// Entrada con el foco (el "cursor" del teclado).
    pub focus: Option<u32>,
    /// Punto de partida de Mayús+clic.
    pub anchor: Option<u32>,
}

impl Selection {
    pub fn clear(&mut self) {
        self.items.clear();
        self.focus = None;
        self.anchor = None;
    }

    pub fn select_only(&mut self, entry: u32) {
        self.items.clear();
        self.items.insert(entry);
        self.focus = Some(entry);
        self.anchor = Some(entry);
    }

    pub fn toggle(&mut self, entry: u32) {
        if !self.items.remove(&entry) {
            self.items.insert(entry);
        }
        self.focus = Some(entry);
        self.anchor = Some(entry);
    }

    /// Selecciona todas las filas entre el ancla y `entry` (Mayús+clic).
    pub fn select_range(&mut self, listing: &Listing, entry: u32) {
        let anchor = self.anchor.unwrap_or(entry);
        let (Some(a), Some(b)) = (listing.row_of(anchor), listing.row_of(entry)) else {
            self.select_only(entry);
            return;
        };
        let (lo, hi) = (a.min(b), a.max(b));
        self.items = listing.order[lo..=hi].iter().copied().collect();
        self.focus = Some(entry);
    }
}

/// Anchuras de columna de la vista de detalles (redimensionables).
#[derive(Clone, Copy)]
pub struct Columns {
    pub name: f32,
    pub modified: f32,
    pub kind: f32,
    pub size: f32,
}

impl Default for Columns {
    fn default() -> Self {
        Self { name: 340.0, modified: 150.0, kind: 170.0, size: 100.0 }
    }
}

pub struct Tab {
    pub history: History,
    pub listing: Listing,
    pub selection: Selection,
    pub sort: SortSpec,
    pub columns: Columns,
    /// Si es `true`, la próxima vez que se dibuje la lista se desplaza al foco.
    pub scroll_to_focus: bool,
    /// Modo edición de la barra de direcciones (texto en vez de migas de pan).
    pub address_edit: Option<String>,
    /// Renombrado en curso dentro de una fila (F2).
    pub rename: Option<RenameEdit>,
    pub view: ViewMode,
    /// Recarga "suave" en curso: el listado nuevo se llena aparte y sustituye al
    /// visible solo cuando está completo. Así la vista no parpadea ni pierde el
    /// desplazamiento cuando algo cambia en la carpeta.
    pub staging: Option<Staging>,
    /// Texto de la caja de búsqueda (filtra la carpeta actual al escribir).
    pub filter_text: String,
    /// Columnas de la cuadrícula en las vistas de iconos y lista (para las flechas).
    pub grid_cols: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Details,
    List,
    Icons,
}

pub struct Staging {
    pub listing: Listing,
    /// Nombres a seleccionar cuando el listado nuevo esté listo.
    pub select: Vec<String>,
    pub focus: Option<String>,
    /// Nombre a poner en modo renombrar (carpeta recién creada).
    pub rename: Option<String>,
}

/// Estado del cuadro de texto de renombrar.
pub struct RenameEdit {
    /// Entrada que se renombra (índice en `Listing::entries`).
    pub entry: u32,
    pub text: String,
    /// `true` hasta el primer fotograma: entonces se le da el foco y se selecciona
    /// el nombre sin la extensión (como hace Windows).
    pub fresh: bool,
}

impl Tab {
    pub fn new(start: Location) -> Self {
        Self {
            history: History::new(start),
            listing: Listing::empty(),
            selection: Selection::default(),
            sort: SortSpec::default(),
            columns: Columns::default(),
            scroll_to_focus: false,
            address_edit: None,
            rename: None,
            view: ViewMode::Details,
            staging: None,
            filter_text: String::new(),
            grid_cols: 1,
        }
    }

    pub fn location(&self) -> &Location {
        self.history.current()
    }

    /// Rutas completas de los elementos seleccionados, en el orden en que se ven.
    pub fn selected_paths(&self) -> Vec<PathBuf> {
        let Some(dir) = self.location().dir() else { return Vec::new() };
        self.listing
            .order
            .iter()
            .filter(|i| self.selection.items.contains(i))
            .map(|&i| dir.join(&*self.listing.entries[i as usize].name))
            .collect()
    }

    /// Nombres seleccionados y con el foco (para conservarlos al recargar).
    pub fn selection_names(&self) -> (Vec<String>, Option<String>) {
        let name = |i: u32| self.listing.entries[i as usize].name.to_string();
        (self.selection.items.iter().map(|&i| name(i)).collect(), self.selection.focus.map(name))
    }

    /// Termina una recarga suave: cambia el listado y recupera la selección por nombre.
    pub fn finish_staging(&mut self) {
        let Some(st) = self.staging.take() else { return };
        let filter = self.filter_text.clone();
        self.listing = st.listing;
        self.listing.set_filter(&filter, self.sort);
        self.selection.clear();
        for name in &st.select {
            if let Some(i) = self.listing.find(name) {
                self.selection.items.insert(i);
                self.selection.focus = Some(i);
                self.selection.anchor.get_or_insert(i);
            }
        }
        if let Some(i) = st.focus.as_deref().and_then(|n| self.listing.find(n)) {
            self.selection.focus = Some(i);
        }
        if let Some(i) = st.rename.as_deref().and_then(|n| self.listing.find(n)) {
            self.start_rename(i);
        }
        if !st.select.is_empty() {
            self.scroll_to_focus = true;
        }
        // Si un renombrado en curso apuntaba a una entrada que ya no existe, se cancela.
        if self.rename.as_ref().is_some_and(|r| r.entry as usize >= self.listing.entries.len()) {
            self.rename = None;
        }
    }

    /// Título corto para la pestaña.
    pub fn title(&self) -> String {
        match self.location() {
            Location::Home => "Inicio".into(),
            Location::ThisPc => "Este equipo".into(),
            Location::Path(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string()),
            Location::Search { query, .. } => format!("Buscar «{query}»"),
        }
    }

    /// Empieza a renombrar una entrada.
    pub fn start_rename(&mut self, entry: u32) {
        let text = self.listing.entries[entry as usize].name.to_string();
        self.selection.select_only(entry);
        self.scroll_to_focus = true;
        self.rename = Some(RenameEdit { entry, text, fresh: true });
    }

    /// Clic en una cabecera: misma columna → invierte; otra → ascendente
    /// (salvo fecha y tamaño, que empiezan por lo más nuevo / más grande, como Windows).
    pub fn toggle_sort(&mut self, key: SortKey) {
        self.sort = if self.sort.key == key {
            SortSpec { key, descending: !self.sort.descending }
        } else {
            SortSpec { key, descending: matches!(key, SortKey::Modified | SortKey::Size) }
        };
        self.listing.resort(self.sort);
        self.scroll_to_focus = true;
    }
}
