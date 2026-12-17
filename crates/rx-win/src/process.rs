//! Medidas del propio proceso, para el benchmark: tiempo desde el arranque y memoria.

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

fn to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

/// Milisegundos desde que Windows **creó** el proceso.
///
/// Es más honesto que medir desde `main()`: incluye la carga del .exe y de las
/// DLL, que también forman parte de lo que el usuario espera al arrancar.
pub fn ms_since_process_start() -> f64 {
    let (mut created, mut exit, mut kernel, mut user) = Default::default();
    // SAFETY: GetCurrentProcess devuelve un pseudo-handle que no hay que cerrar.
    // Los cuatro punteros apuntan a FILETIME válidos en la pila.
    let ok = unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut created, &mut exit, &mut kernel, &mut user)
    }
    .is_ok();
    if !ok {
        return f64::NAN;
    }
    // SAFETY: sin parámetros; devuelve la hora del sistema con precisión < 1 µs.
    let now = unsafe { GetSystemTimePreciseAsFileTime() };
    // FILETIME cuenta en unidades de 100 ns: 10.000 unidades = 1 ms.
    (to_u64(now).saturating_sub(to_u64(created))) as f64 / 10_000.0
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MemoryInfo {
    /// "Conjunto de trabajo privado": lo que muestra el Administrador de tareas en
    /// la columna Memoria. Es la métrica de nuestro objetivo de < 80 MB.
    pub private_working_set: u64,
    /// Conjunto de trabajo total (incluye DLL compartidas con otros procesos).
    pub working_set: u64,
    /// Memoria privada comprometida (reservada aunque no esté en RAM).
    pub private_bytes: u64,
}

pub fn memory_info() -> MemoryInfo {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX2 {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
        ..Default::default()
    };
    // SAFETY: la API acepta la versión EX2 de la estructura si `cb` indica su tamaño;
    // por eso convertimos el puntero al tipo base que pide la firma.
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
            counters.cb,
        )
    }
    .is_ok();
    if !ok {
        return MemoryInfo::default();
    }
    MemoryInfo {
        private_working_set: counters.PrivateWorkingSetSize as u64,
        working_set: counters.WorkingSetSize as u64,
        private_bytes: counters.PrivateUsage as u64,
    }
}
