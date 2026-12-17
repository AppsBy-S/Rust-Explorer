//! Fechas: de FILETIME (lo que da el sistema de archivos) a texto en hora local.

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

/// Formatea un FILETIME (UTC) como "17/12/2026 16:35" en la zona horaria local.
///
/// Usamos la API de Windows en vez de calcular a mano porque las reglas de horario
/// de verano cambian según el año y la zona; Windows ya las conoce. Solo se llama
/// para las filas visibles, así que su coste (microsegundos) no importa.
pub fn format_filetime(ft: u64) -> String {
    if ft == 0 {
        return String::new();
    }
    let ft = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: punteros a estructuras válidas en la pila. `None` = zona horaria actual.
    let ok = unsafe {
        FileTimeToSystemTime(&ft, &mut utc).is_ok()
            && SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_ok()
    };
    if !ok {
        return String::new();
    }
    format!(
        "{:02}/{:02}/{:04} {:02}:{:02}",
        local.wDay, local.wMonth, local.wYear, local.wHour, local.wMinute
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_a_known_date() {
        // 2020-06-15 12:00 UTC en FILETIME. La hora local depende de la máquina,
        // así que comprobamos solo la parte que no cambia con la zona.
        let ft: u64 = 132_366_096_000_000_000;
        let text = format_filetime(ft);
        assert!(text.contains("/06/2020"), "{text}");
        assert_eq!(format_filetime(0), "");
    }
}
