//! Papelera de reciclaje y copia nativa de archivos.
//!
//! **Papelera**: el prompt proponía el crate `trash`, pero hoy está marcado como
//! *sin mantenimiento*. Como de todas formas usa por debajo la misma API que
//! llamamos aquí (`IFileOperation`), lo hacemos directamente: son pocas líneas y
//! controlamos un detalle de seguridad importante (ver `FOF_WANTNUKEWARNING`).
//!
//! **Copia**: `CopyFileExW` es la función que usa el propio Explorador. Copia en
//! el kernel, conserva atributos y fechas, aprovecha la copia en el servidor en
//! unidades de red (ODX), y nos llama periódicamente para informar del progreso y
//! preguntar si seguimos (así funciona la cancelación a mitad de archivo).

use std::io;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_REQUEST_ABORTED, HANDLE};
use windows::Win32::Storage::FileSystem::{
    COPY_FILE_FAIL_IF_EXISTS, COPYPROGRESSROUTINE_PROGRESS, CopyFileExW, LPPROGRESS_ROUTINE_CALLBACK_REASON,
    PROGRESS_CANCEL, PROGRESS_CONTINUE,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::UI::Shell::{
    FILEOPERATION_FLAGS, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
    FOFX_RECYCLEONDELETE, FileOperation, IFileOperation, IShellItem, SHCreateItemFromParsingName,
};
use windows::core::HSTRING;

/// Manda rutas a la papelera de reciclaje. Requiere un [`crate::ComGuard`] en el hilo.
///
/// Banderas elegidas:
/// - `FOF_ALLOWUNDO` + `FOFX_RECYCLEONDELETE`: a la papelera, no borrar.
/// - `FOF_NOCONFIRMATION` + `FOF_SILENT`: sin el diálogo "¿Seguro…?" ni la barra de
///   progreso de Windows (la confirmación y el progreso los muestra nuestra app).
/// - **`FOF_WANTNUKEWARNING`**: si algo NO cabe en la papelera (es enorme, o está en
///   una unidad de red, que no tiene papelera), Windows avisa antes de borrarlo
///   para siempre. Sin esta bandera, `FOF_NOCONFIRMATION` respondería "Sí" a ese
///   aviso en silencio y se perdería el archivo. Es la diferencia entre "a la
///   papelera" y "probablemente a la papelera".
pub fn recycle(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let flags = FILEOPERATION_FLAGS(
        FOF_ALLOWUNDO.0
            | FOF_NOCONFIRMATION.0
            | FOF_SILENT.0
            | FOF_NOERRORUI.0
            | FOF_WANTNUKEWARNING.0
            | FOFX_RECYCLEONDELETE.0,
    );
    // SAFETY: llamadas COM normales. CoCreateInstance devuelve un puntero de
    // interfaz con su contador de referencias; el crate `windows` lo envuelve en un
    // tipo que llama a Release al salir del ámbito. Las cadenas HSTRING viven
    // durante cada llamada.
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL).map_err(|e| e.message())?;
        op.SetOperationFlags(flags).map_err(|e| e.message())?;
        for p in paths {
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(p.as_os_str()), None)
                .map_err(|e| format!("{}: {}", p.display(), e.message()))?;
            op.DeleteItem(&item, None).map_err(|e| e.message())?;
        }
        op.PerformOperations().map_err(|e| e.message())?;
        if op.GetAnyOperationsAborted().map(|b| b.as_bool()).unwrap_or(false) {
            return Err("Operación cancelada: algunos elementos no se enviaron a la papelera.".into());
        }
    }
    Ok(())
}

/// Datos que pasamos al callback de `CopyFileExW` a través de un puntero.
struct CopyState<'a> {
    on_bytes: &'a mut dyn FnMut(u64) -> bool,
}

/// El callback que Windows llama durante la copia. Debe ser `extern "system"`
/// (la convención de llamada de Win32) y no puede capturar variables como un
/// cierre de Rust, por eso el estado le llega como puntero en `lpdata`.
unsafe extern "system" fn progress_routine(
    _total_size: i64,
    transferred: i64,
    _stream_size: i64,
    _stream_transferred: i64,
    _stream_number: u32,
    _reason: LPPROGRESS_ROUTINE_CALLBACK_REASON,
    _src: HANDLE,
    _dst: HANDLE,
    data: *const core::ffi::c_void,
) -> COPYPROGRESSROUTINE_PROGRESS {
    // SAFETY: `data` es el puntero a `CopyState` que pasamos en `copy_file`, que
    // sigue vivo porque CopyFileExW no vuelve hasta terminar, y solo se usa desde
    // este mismo hilo.
    let state = unsafe { &mut *(data as *mut CopyState) };
    if (state.on_bytes)(transferred as u64) { PROGRESS_CONTINUE } else { PROGRESS_CANCEL }
}

/// Copia un archivo con `CopyFileExW`. Nunca sobrescribe (el conflicto ya lo
/// resolvió el núcleo). Si `on_bytes` devuelve `false`, cancela y devuelve
/// `ErrorKind::Interrupted`; Windows borra solo la copia incompleta.
pub fn copy_file(from: &Path, to: &Path, on_bytes: &mut dyn FnMut(u64) -> bool) -> io::Result<()> {
    let mut state = CopyState { on_bytes };
    // SAFETY: rutas válidas que viven durante la llamada; el puntero a `state`
    // es válido hasta que CopyFileExW vuelve (ver `progress_routine`).
    let result = unsafe {
        CopyFileExW(
            &HSTRING::from(from.as_os_str()),
            &HSTRING::from(to.as_os_str()),
            Some(progress_routine),
            Some(&mut state as *mut CopyState as *const _),
            None,
            COPY_FILE_FAIL_IF_EXISTS,
        )
    };
    match result {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_REQUEST_ABORTED.to_hresult() => Err(io::ErrorKind::Interrupted.into()),
        Err(e) => Err(io::Error::from_raw_os_error((e.code().0 & 0xFFFF) as i32)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // La papelera y el portapapeles no se prueban automáticamente: tocarían tu
    // papelera y tu portapapeles reales. Se prueban a mano (ver ROADMAP.md).

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rx-win-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn native_copy_reports_progress_and_never_overwrites() {
        let d = temp_dir("copy");
        let (a, b) = (d.join("a.bin"), d.join("b.bin"));
        std::fs::write(&a, vec![5u8; 200_000]).unwrap();
        let mut last = 0;
        copy_file(&a, &b, &mut |n| {
            last = n;
            true
        })
        .unwrap();
        assert_eq!(last, 200_000);
        assert_eq!(std::fs::read(&b).unwrap().len(), 200_000);
        assert!(copy_file(&a, &b, &mut |_| true).is_err(), "no debe sobrescribir");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn native_copy_cancel_is_interrupted() {
        let d = temp_dir("cancel");
        let (a, b) = (d.join("a.bin"), d.join("b.bin"));
        std::fs::write(&a, vec![5u8; 4 * 1024 * 1024]).unwrap();
        let err = copy_file(&a, &b, &mut |_| false).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
        assert!(!b.exists(), "Windows borra la copia incompleta");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
