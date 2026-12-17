//! Estado de una pestaña: dónde está, qué contiene y qué hay seleccionado.
//!
//! En la Fase 1 hay una sola pestaña, pero el estado ya está separado por pestaña
//! para que la Fase 3 (pestañas) sea añadir un `Vec<Tab>`.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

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
}

impl Listing {
    pub fn new(generation: u64) -> Self {
        Self {
            generation,
            entries: Vec::new(),
            order: Vec::new(),
            loading: true,
            error: None,
            hidden: 0,
            elapsed: None,
            total_bytes: 0,
        }
    }

    pub fn empty() -> Self {
        Self { loading: false, ..Self::new(0) }
    }

    /// Añade un lote y lo coloca en su sitio sin reordenar todo (fusión O(n)).
    pub fn push_batch(&mut self, batch: Vec<Entry>, sort: SortSpec) {
        let from = self.entries.len();
        self.total_bytes += batch.iter().map(|e| e.size).sum::<u64>();
        self.entries.extend(batch);
        merge_new(&self.entries, &mut self.order, from, sort);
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
        }
    }

    pub fn location(&self) -> &Location {
        self.history.current()
    }

    /// Rutas completas de los elementos seleccionados, en el orden en que se ven.
    pub fn selected_paths(&self) -> Vec<PathBuf> {
        let Some(dir) = self.location().as_path() else { return Vec::new() };
        self.listing
            .order
            .iter()
            .filter(|i| self.selection.items.contains(i))
            .map(|&i| dir.join(&*self.listing.entries[i as usize].name))
            .collect()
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
