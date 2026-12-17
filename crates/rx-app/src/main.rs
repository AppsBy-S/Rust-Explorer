//! Punto de entrada de Rust Explorer.
//!
//! Aquí solo se leen los argumentos, se configura la ventana y se arranca eframe.
//! El estado y la interfaz están en `app.rs`.

// En release, el .exe es una app "de ventana": sin consola negra detrás.
// En debug dejamos la consola para ver mensajes de error.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod archive_cache;
mod bench;
mod icons;
mod jobs;
mod preview;
mod settings;
mod state;
mod theme;
mod thumbs;
mod views;
mod watch;
mod workers;

use std::path::PathBuf;

fn main() -> eframe::Result {
    // `--unregister`: lo usa el desinstalador para quitar la integración con
    // Windows (Fase 5) sin abrir ninguna ventana.
    if std::env::args().any(|a| a == "--unregister") {
        if let Ok(exe) = std::env::current_exe() {
            let _ = rx_win::integration::Registry::default().remove_all(&exe);
        }
        return Ok(());
    }

    // Lo primero de todo: así medimos cuánto tarda el resto en llegar a pantalla.
    let startup_ms = rx_win::process::ms_since_process_start();

    let args = Args::parse();
    if args.bench_out.is_some() {
        let _ = bench::MEM_AT_MAIN.set(rx_win::process::memory_info().private_working_set);
    }

    // OpenGL (glow) por defecto: arranca unas 10 veces antes y gasta unos 50 MB menos
    // que wgpu. El «modo compatible» (Aspecto, o `--compatible`) usa wgpu/DirectX
    // para equipos donde OpenGL deja la ventana en blanco.
    let compat = cfg!(feature = "wgpu") || args.compat || (args.bench_out.is_none() && settings::load().compat_render);
    let renderer = if compat { eframe::Renderer::Wgpu } else { eframe::Renderer::Glow };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Rust Explorer")
            // Icono de la ventana (64×64 RGBA ya decodificado: generado con `cargo xtask icon`).
            .with_icon(egui::IconData { rgba: include_bytes!("../../../assets/app-64.rgba").to_vec(), width: 64, height: 64 })
            .with_inner_size([1100.0, 700.0])
            .with_min_inner_size([520.0, 320.0])
            // Ventana transparente: sin esto, DWM no puede mostrar Mica/Acrylic detrás.
            .with_transparent(true),
        renderer,
        // Ctrl+C/X/V los gestionamos nosotros: en la lista copian ARCHIVOS, y egui
        // por defecto los convierte en copiar/pegar texto (y Mayús+Supr en "cortar",
        // que para nosotros es "eliminar definitivamente"). Ver `raw_input_hook`.
        clipboard_shortcuts: false,
        ..Default::default()
    };

    eframe::run_native(
        "Rust Explorer",
        options,
        Box::new(move |cc| Ok(Box::new(app::ExplorerApp::new(cc, args, startup_ms)))),
    )
}

/// Argumentos de línea de comandos. Son pocos, así que los leemos a mano en vez
/// de añadir una dependencia como `clap`.
#[derive(Debug, Default, Clone)]
pub struct Args {
    /// Carpeta inicial (opcional).
    pub start: Option<PathBuf>,
    /// Modo benchmark: abre la carpeta, mide y se cierra (ver `bench.rs`).
    pub bench_out: Option<PathBuf>,
    /// `--compatible`: dibujar con wgpu/DirectX esta vez (ver `settings::Settings::compat_render`).
    pub compat: bool,
    /// `--skin <nombre>`: abrir con esa skin solo esta vez, sin tocar los ajustes
    /// guardados (útil para probar skins).
    pub skin: Option<String>,
}

impl Args {
    fn parse() -> Self {
        let mut args = Args::default();
        let mut it = std::env::args_os().skip(1);
        while let Some(arg) = it.next() {
            match arg.to_str() {
                Some("--bench-out") => args.bench_out = it.next().map(PathBuf::from),
                Some("--compatible") => args.compat = true,
                Some("--skin") => args.skin = it.next().map(|s| s.to_string_lossy().into_owned()),
                _ => args.start = Some(PathBuf::from(arg)),
            }
        }
        args
    }
}
