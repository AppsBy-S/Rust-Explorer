//! Vigilancia en vivo de la carpeta visible con el crate `notify`.
//!
//! En Windows, `notify` usa `ReadDirectoryChangesW`: el sistema nos avisa cuando
//! algo se crea, borra, renombra o modifica en la carpeta, sin que tengamos que
//! mirar cada poco (cero CPU en reposo).
//!
//! Vigilamos **solo la carpeta de la pestaña activa** y sin subcarpetas
//! (`NonRecursive`): es lo que se ve. Al cambiar de carpeta o de pestaña se
//! vigila la nueva y se deja la anterior.
//!
//! Los avisos llegan a ráfagas (copiar 1.000 archivos = miles de avisos). El hilo
//! de `notify` solo manda "esta carpeta cambió"; la app espera a que pase un
//! momento sin avisos y entonces recarga una vez (ver `ExplorerApp::watch_tick`).

use std::path::{Path, PathBuf};

use crossbeam_channel::Sender;
use egui::Context;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::workers::Event;

pub struct FolderWatch {
    watcher: Option<RecommendedWatcher>,
    current: Option<PathBuf>,
    tx: Sender<Event>,
    ctx: Context,
    /// Qué evento mandar (la misma vigilancia sirve para la carpeta y para la skin).
    make: fn(PathBuf) -> Event,
}

impl FolderWatch {
    pub fn new(tx: Sender<Event>, ctx: Context, make: fn(PathBuf) -> Event) -> Self {
        Self { watcher: None, current: None, tx, ctx, make }
    }

    /// Vigila `path` (o nada, con `None`). No hace nada si ya era esa carpeta.
    pub fn set(&mut self, path: Option<&Path>) {
        if self.current.as_deref() == path {
            return;
        }
        // Soltar el vigilante anterior deja de vigilar su carpeta.
        self.watcher = None;
        self.current = path.map(Path::to_path_buf);
        let Some(path) = path else { return };

        let (tx, ctx, watched, make) = (self.tx.clone(), self.ctx.clone(), path.to_path_buf(), self.make);
        let handler = move |res: notify::Result<notify::Event>| {
            // Errores (p. ej. la carpeta se borró): recargar mostrará qué pasa.
            let relevant = match &res {
                Ok(e) => !matches!(e.kind, notify::EventKind::Access(_)),
                Err(_) => true,
            };
            if relevant {
                let _ = tx.send(make(watched.clone()));
                ctx.request_repaint();
            }
        };
        match notify::recommended_watcher(handler) {
            Ok(mut w) => {
                // Si no se puede vigilar (unidad de red sin soporte, sin permiso…),
                // la app funciona igual: solo no se actualizará sola.
                if w.watch(path, RecursiveMode::NonRecursive).is_ok() {
                    self.watcher = Some(w);
                }
            }
            Err(_) => self.watcher = None,
        }
    }
}
