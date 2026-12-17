//! Unidades de disco para "Este equipo" y el panel lateral.

use std::path::PathBuf;

use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows::core::HSTRING;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Optical,
    Ram,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct DriveInfo {
    /// `C:\`
    pub root: PathBuf,
    pub letter: char,
    /// Etiqueta del volumen; vacía si no tiene.
    pub label: String,
    pub kind: DriveKind,
    pub total_bytes: Option<u64>,
    pub free_bytes: Option<u64>,
}

impl DriveInfo {
    /// Nombre como en el Explorador: "Datos (D:)" o "Disco local (C:)".
    pub fn display_name(&self) -> String {
        let label = if !self.label.is_empty() {
            self.label.as_str()
        } else {
            match self.kind {
                DriveKind::Fixed => "Disco local",
                DriveKind::Removable => "Unidad USB",
                DriveKind::Network => "Unidad de red",
                DriveKind::Optical => "Unidad de DVD",
                DriveKind::Ram => "Disco RAM",
                DriveKind::Unknown => "Unidad",
            }
        };
        format!("{label} ({}:)", self.letter)
    }
}

/// Enumera las unidades con su etiqueta y espacio libre.
///
/// **Lenta en algunos casos**: una unidad de red desconectada o un lector de DVD
/// vacío pueden tardar segundos en responder. Llamar SIEMPRE desde un hilo de fondo.
/// Para unidades de red no pedimos etiqueta ni espacio, que son lo que más tarda.
pub fn list_drives() -> Vec<DriveInfo> {
    // SAFETY: sin parámetros; devuelve una máscara de bits (bit 0 = A:, bit 1 = B:…).
    let mask = unsafe { GetLogicalDrives() };
    let mut drives = Vec::new();
    for i in 0..26u8 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i) as char;
        let root = format!("{letter}:\\");
        let hroot = HSTRING::from(root.as_str());

        // SAFETY: `hroot` es una cadena válida terminada en cero que vive durante la llamada.
        let kind = match unsafe { GetDriveTypeW(&hroot) } {
            2 => DriveKind::Removable,
            3 => DriveKind::Fixed,
            4 => DriveKind::Network,
            5 => DriveKind::Optical,
            6 => DriveKind::Ram,
            _ => DriveKind::Unknown,
        };

        let mut label = String::new();
        let (mut total, mut free) = (None, None);
        if kind != DriveKind::Network {
            let mut buf = [0u16; 261];
            // SAFETY: pasamos un búfer en la pila con su longitud (el slice la lleva);
            // los demás datos opcionales no se piden (None).
            if unsafe { GetVolumeInformationW(&hroot, Some(&mut buf), None, None, None, None) }
                .is_ok()
            {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                label = String::from_utf16_lossy(&buf[..len]);
            }
            let (mut avail, mut tot) = (0u64, 0u64);
            // SAFETY: punteros a dos u64 de la pila, válidos durante la llamada.
            if unsafe { GetDiskFreeSpaceExW(&hroot, Some(&mut avail), Some(&mut tot), None) }
                .is_ok()
            {
                total = Some(tot);
                free = Some(avail);
            }
        }
        drives.push(DriveInfo {
            root: PathBuf::from(root),
            letter,
            label,
            kind,
            total_bytes: total,
            free_bytes: free,
        });
    }
    drives
}
