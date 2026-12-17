//! # rx-core
//!
//! El núcleo de Rust Explorer: todo lo que tiene que ver con archivos y que no
//! depende ni de la interfaz ni de APIs especiales de Windows. Gracias a esa
//! separación, se prueba con `cargo test` sin abrir ninguna ventana.
//!
//! Este crate prohíbe `unsafe` a nivel de compilador: el FFI vive en `rx-win`.
#![forbid(unsafe_code)]

pub mod archive;
pub mod entry;
pub mod format;
pub mod listing;
pub mod nav;
pub mod ops;
pub mod search;
pub mod sort;
pub mod undo;

pub use entry::{Entry, FileKind};
pub use listing::{ListOptions, ListSummary, list_dir, list_dir_all};
pub use sort::{SortKey, SortSpec};
