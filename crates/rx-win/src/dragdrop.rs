//! Arrastrar archivos DESDE la app hacia otras aplicaciones (Explorador, escritorio,
//! un correo…).
//!
//! Para arrastrar hacia fuera, Windows usa OLE: hace falta un `IDataObject` (qué
//! se arrastra) y un `IDropSource` (cómo reacciona el ratón). Implementar
//! `IDataObject` a mano son cientos de líneas, pero hay un atajo: el propio shell
//! sabe crear el objeto de datos de una lista de archivos (el mismo que usa el
//! Explorador), y `SHDoDragDrop` pone un `IDropSource` por defecto con las
//! imágenes de arrastre de Windows. Así que solo enlazamos piezas del sistema.
//!
//! `SHDoDragDrop` no vuelve hasta que se suelta el ratón. Lo llamamos en un hilo
//! propio (con OLE inicializado) para no congelar la interfaz mientras tanto.

use std::path::PathBuf;

use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, OleInitialize, OleUninitialize};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{BHID_DataObject, ILFree, IShellItemArray, SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHParseDisplayName};
use windows::core::HSTRING;

/// Resultado de un arrastre hacia fuera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragResult {
    Copied,
    Moved,
    Linked,
    Cancelled,
}

/// Empieza a arrastrar `paths` hacia otras apps. **Bloquea** hasta que se suelta:
/// llamar desde un hilo de fondo.
pub fn drag_files_out(paths: &[PathBuf]) -> Result<DragResult, String> {
    // SAFETY: OleInitialize prepara este hilo para OLE (incluye COM en modo STA);
    // se equilibra con OleUninitialize al final de esta función.
    unsafe { OleInitialize(None) }.map_err(|e| e.message())?;
    let result = (|| {
        // 1. Ruta → PIDL (el "identificador" interno del shell para cada elemento).
        let mut pidls: Vec<*const ITEMIDLIST> = Vec::with_capacity(paths.len());
        for p in paths {
            let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
            // SAFETY: `pidl` recibe memoria reservada por el shell, que liberamos
            // con ILFree más abajo pase lo que pase.
            let r = unsafe { SHParseDisplayName(&HSTRING::from(p.as_os_str()), None, &mut pidl, 0, None) };
            if r.is_err() || pidl.is_null() {
                free_all(&pidls);
                return Err(format!("No se puede arrastrar «{}»", p.display()));
            }
            pidls.push(pidl);
        }
        // 2. PIDLs → IShellItemArray → IDataObject del shell.
        // SAFETY: los PIDL son válidos hasta free_all; las interfaces COM se liberan solas.
        let res = unsafe {
            SHCreateShellItemArrayFromIDLists(&pidls).and_then(|arr: IShellItemArray| {
                let data: IDataObject = arr.BindToHandler(None, &BHID_DataObject)?;
                // 3. Arrastre con el IDropSource por defecto del shell (pdsrc = None).
                SHDoDragDrop(None, &data, None, DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0))
            })
        };
        free_all(&pidls);
        let effect = res.map_err(|e| e.message())?;
        Ok(if effect.0 & DROPEFFECT_MOVE.0 != 0 {
            DragResult::Moved
        } else if effect.0 & DROPEFFECT_COPY.0 != 0 {
            DragResult::Copied
        } else if effect.0 & DROPEFFECT_LINK.0 != 0 {
            DragResult::Linked
        } else {
            DragResult::Cancelled
        })
    })();
    // SAFETY: equilibra el OleInitialize con éxito de este hilo.
    unsafe { OleUninitialize() };
    result
}

fn free_all(pidls: &[*const ITEMIDLIST]) {
    for &p in pidls {
        // SAFETY: cada PIDL viene de SHParseDisplayName y se libera una sola vez.
        unsafe { ILFree(Some(p)) };
    }
}
