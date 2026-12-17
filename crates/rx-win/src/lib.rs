//! # rx-win — la única capa FFI de Rust Explorer
//!
//! Todo el código `unsafe` del proyecto está en este crate. Cada bloque `unsafe`
//! lleva un comentario `SAFETY:` que explica por qué es correcto: qué garantiza
//! Windows, qué tamaños de búfer pasamos y quién libera la memoria.
//!
//! ¿Por qué hace falta `unsafe`? Las funciones de Win32 son funciones de C. El
//! compilador de Rust no puede comprobar que les pasamos punteros válidos ni que
//! los búferes tienen el tamaño que decimos, así que nos obliga a marcarlo y a
//! asumir esa responsabilidad. Lo encerramos aquí detrás de funciones seguras
//! para que el resto de la app no tenga que pensar en ello.
//!
//! Ninguna función de este crate debe llamarse desde el hilo de la interfaz si
//! puede tocar el disco o la red (unidades, abrir archivos…): lo indica su documentación.

#![cfg(windows)]
// Exigimos que cada operación insegura dentro de una `unsafe fn` vaya en su
// propio bloque `unsafe { }`, para poder documentarla una a una.
#![deny(unsafe_op_in_unsafe_fn)]

pub mod backdrop;
pub mod clipboard;
pub mod dragdrop;
pub mod fileops;
pub mod integration;
pub mod drives;
pub mod process;
pub mod shell;
pub mod shellmenu;
pub mod thumbnail;
pub mod time;

pub use backdrop::{Material, hwnd_of, set_backdrop};
pub use drives::{DriveInfo, DriveKind, list_drives};
pub use shell::{ComGuard, KnownFolder, known_folder, open_default, type_name};
