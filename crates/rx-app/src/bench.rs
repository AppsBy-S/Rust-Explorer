//! Modo benchmark: `rust-explorer.exe <carpeta> --bench-out resultado.json`.
//!
//! La app abre la carpeta, apunta cuándo pasa cada hito, espera a que la memoria
//! se estabilice, escribe un JSON y se cierra sola. `cargo xtask bench` la lanza
//! varias veces y calcula medianas. Los tiempos se miden desde que Windows creó
//! el proceso (ver `rx_win::process`), no desde `main()`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use rx_win::process::{memory_info, ms_since_process_start};

/// Cuánto esperamos tras terminar el listado antes de medir la memoria.
const SETTLE: Duration = Duration::from_millis(1500);

/// Memoria privada medida al principio de main(), antes de crear la ventana.
pub static MEM_AT_MAIN: std::sync::OnceLock<u64> = std::sync::OnceLock::new();

pub struct Bench {
    out: PathBuf,
    pub startup_ms: f64,
    pub first_frame_ms: Option<f64>,
    pub first_content_ms: Option<f64>,
    pub listing_done_ms: Option<f64>,
    pub entries: usize,
    /// Memoria al entrar en main(), antes de crear la ventana y OpenGL.
    mem_at_start: u64,
    done_at: Option<Instant>,
    written: bool,
}

impl Bench {
    pub fn new(out: PathBuf, startup_ms: f64) -> Self {
        Self {
            out,
            startup_ms,
            first_frame_ms: None,
            first_content_ms: None,
            listing_done_ms: None,
            entries: 0,
            mem_at_start: MEM_AT_MAIN.get().copied().unwrap_or(0),
            done_at: None,
            written: false,
        }
    }

    /// Llamar al final de cada fotograma. Devuelve `true` cuando hay que cerrar.
    pub fn on_frame(&mut self, ctx: &egui::Context, visible_rows: usize, listing_done: bool, entries: usize) -> bool {
        let now = ms_since_process_start();
        self.first_frame_ms.get_or_insert(now);
        if visible_rows > 0 {
            self.first_content_ms.get_or_insert(now);
        }
        if listing_done && self.listing_done_ms.is_none() {
            self.listing_done_ms = Some(now);
            self.entries = entries;
            self.done_at = Some(Instant::now());
        }
        // Mientras esperamos, pedimos otro fotograma para volver a comprobar.
        ctx.request_repaint_after(Duration::from_millis(100));
        match self.done_at {
            Some(t) if t.elapsed() >= SETTLE && !self.written => {
                self.write();
                self.written = true;
                true
            }
            _ => false,
        }
    }

    fn write(&self) {
        let mem = memory_info();
        // JSON escrito a mano: son seis números y no merece la pena traer `serde_json`.
        let opt = |v: Option<f64>| v.map_or("null".to_string(), |v| format!("{v:.1}"));
        let json = format!(
            "{{\"process_start_to_main_ms\":{:.1},\"private_ws_at_main\":{},\"first_frame_ms\":{},\"first_content_ms\":{},\"listing_done_ms\":{},\"entries\":{},\"private_working_set\":{},\"working_set\":{},\"private_bytes\":{}}}\n",
            self.startup_ms,
            self.mem_at_start,
            opt(self.first_frame_ms),
            opt(self.first_content_ms),
            opt(self.listing_done_ms),
            self.entries,
            mem.private_working_set,
            mem.working_set,
            mem.private_bytes,
        );
        let _ = std::fs::write(&self.out, json);
    }
}
