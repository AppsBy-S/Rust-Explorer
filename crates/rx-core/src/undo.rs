//! Deshacer (Ctrl+Z) para renombrar, mover y crear.
//!
//! Cada operación que se puede deshacer deja un [`UndoRecord`] en una pila. Deshacer
//! hace la operación inversa, **pero solo si el disco sigue como lo dejamos**: si
//! entretanto alguien borró o movió el archivo, no adivinamos; avisamos y no tocamos nada.
//!
//! Deshacer "crear carpeta" la manda a la **papelera** (no la borra), por si el
//! usuario ya había metido algo dentro.

use std::io;
use std::path::{Path, PathBuf};

use crate::ops::{self, OpHost, TransferKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoRecord {
    Rename { from: PathBuf, to: PathBuf },
    /// Pares (origen original, dónde quedó).
    Move { pairs: Vec<(PathBuf, PathBuf)> },
    CreateFolder { path: PathBuf },
}

impl UndoRecord {
    /// Texto para el aviso "Deshecho: …".
    pub fn describe(&self) -> String {
        let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match self {
            UndoRecord::Rename { from, to } => format!("renombrar «{}» a «{}»", name(from), name(to)),
            UndoRecord::Move { pairs } if pairs.len() == 1 => format!("mover «{}»", name(&pairs[0].0)),
            UndoRecord::Move { pairs } => format!("mover {} elementos", pairs.len()),
            UndoRecord::CreateFolder { path } => format!("crear «{}»", name(path)),
        }
    }
}

/// Pila de deshacer con un límite, para no crecer sin fin en sesiones largas.
#[derive(Debug, Default)]
pub struct UndoStack {
    items: Vec<UndoRecord>,
}

const LIMIT: usize = 100;

impl UndoStack {
    pub fn push(&mut self, record: UndoRecord) {
        if let UndoRecord::Move { pairs } = &record
            && pairs.is_empty()
        {
            return;
        }
        self.items.push(record);
        if self.items.len() > LIMIT {
            self.items.remove(0);
        }
    }

    pub fn pop(&mut self) -> Option<UndoRecord> {
        self.items.pop()
    }

    pub fn peek(&self) -> Option<&UndoRecord> {
        self.items.last()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// Aplica la operación inversa. Devuelve las rutas que han quedado restauradas.
pub fn undo(record: &UndoRecord, host: &mut dyn OpHost) -> io::Result<Vec<PathBuf>> {
    match record {
        UndoRecord::Rename { from, to } => {
            check_state(to, from)?;
            let name = from.file_name().unwrap_or_default().to_string_lossy();
            Ok(vec![ops::rename(to, &name)?])
        }
        UndoRecord::Move { pairs } => {
            let mut restored = Vec::new();
            for (original, now) in pairs.iter().rev() {
                check_state(now, original)?;
                let parent = original.parent().unwrap_or(original.as_path());
                let outcome = ops::transfer(TransferKind::Move, std::slice::from_ref(now), parent, host);
                if let Some((p, e)) = outcome.errors.first() {
                    return Err(io::Error::other(format!("{}: {e}", p.display())));
                }
                // Si al moverlo quedó con otro nombre ("foto (2).jpg"), lo devolvemos al suyo.
                for placed in outcome.created {
                    if placed != *original {
                        let name = original.file_name().unwrap_or_default().to_string_lossy();
                        restored.push(ops::rename(&placed, &name)?);
                    } else {
                        restored.push(placed);
                    }
                }
            }
            Ok(restored)
        }
        UndoRecord::CreateFolder { path } => {
            if !path.exists() {
                return Err(io::Error::new(io::ErrorKind::NotFound, "La carpeta ya no existe."));
            }
            host.trash(std::slice::from_ref(path)).map_err(io::Error::other)?;
            Ok(Vec::new())
        }
    }
}

/// Comprueba que `current` existe y que `original` está libre.
fn check_state(current: &Path, original: &Path) -> io::Result<()> {
    if !current.exists() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("«{}» ya no existe.", current.display())));
    }
    let only_case = current.to_string_lossy().to_lowercase() == original.to_string_lossy().to_lowercase();
    if original.exists() && !only_case {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("Ya hay algo en «{}»; no se deshace para no sobrescribirlo.", original.display()),
        ));
    }
    Ok(())
}
