//! `cargo xtask <orden>`: herramientas de desarrollo de Rust Explorer.
//!
//! - `cargo xtask fixtures` crea las carpetas de prueba en `%TEMP%\rx-bench`.
//! - `cargo xtask bench [--runs N] [--label texto]` compila en release, lanza la
//!   app en modo benchmark contra esas carpetas y guarda las medianas en
//!   `bench/results.md`.
//!
//! Todo ocurre en la carpeta temporal: nunca se tocan carpetas reales.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// Conjuntos de prueba: nombre y número de archivos.
const SETS: [(&str, usize); 3] = [("100", 100), ("5000", 5_000), ("50000", 50_000)];

/// Extensiones variadas para que haya iconos y tipos distintos (y el hilo del shell trabaje).
const EXTS: [&str; 12] = ["txt", "jpg", "png", "mp4", "mp3", "rs", "pdf", "docx", "xlsx", "zip", "exe", "md"];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("fixtures") => {
            fixtures();
        }
        Some("icon") => icon(),
        Some("bench") => {
            let runs = flag(&args, "--runs").and_then(|v| v.parse().ok()).unwrap_or(10);
            let label = flag(&args, "--label").unwrap_or_else(|| "sin etiqueta".into());
            bench(runs, &label);
        }
        _ => {
            eprintln!("Uso: cargo xtask fixtures | cargo xtask bench [--runs N] [--label texto] | cargo xtask icon");
            std::process::exit(2);
        }
    }
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn workspace_root() -> PathBuf {
    // CARGO_MANIFEST_DIR es la carpeta de xtask; la raíz está un nivel arriba.
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn bench_root() -> PathBuf {
    std::env::temp_dir().join("rx-bench")
}

/// Crea (si no existen ya) las carpetas de prueba. Es determinista: mismos
/// nombres y tamaños cada vez, para que las medidas sean comparables.
fn fixtures() -> Vec<(String, PathBuf, usize)> {
    let mut out = Vec::new();
    for (name, count) in SETS {
        let dir = bench_root().join(format!("n{name}"));
        let marker = dir.join(".completo");
        if !marker.exists() {
            println!("Creando {count} archivos en {}…", dir.display());
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("crear carpeta de prueba");
            // Unas cuantas subcarpetas, como en una carpeta real.
            for i in 0..(count / 500).max(3) {
                fs::create_dir(dir.join(format!("carpeta {i}"))).unwrap();
            }
            for i in 0..count {
                let ext = EXTS[i % EXTS.len()];
                let path = dir.join(format!("archivo {i}.{ext}"));
                let f = fs::File::create(&path).expect("crear archivo");
                // `set_len` fija el tamaño sin escribir datos: rápido y suficiente
                // para que la columna Tamaño y su ordenación tengan valores variados.
                f.set_len(((i as u64 * 7919) % 5_000_000) + 1).unwrap();
            }
            fs::write(&marker, count.to_string()).unwrap();
        }
        out.push((name.to_string(), dir, count));
    }
    out
}

#[derive(Default, Clone)]
struct Run {
    first_frame: f64,
    first_content: f64,
    listing_done: f64,
    private_ws: f64,
    working_set: f64,
}

fn bench(runs: usize, label: &str) {
    let sets = fixtures();
    let root = workspace_root();

    println!("Compilando en release…");
    let ok = Command::new(env!("CARGO"))
        .args(["build", "--release", "-p", "rx-app"])
        .current_dir(&root)
        .status()
        .expect("ejecutar cargo")
        .success();
    assert!(ok, "falló la compilación");
    let exe = root.join("target/release/rust-explorer.exe");
    let exe_size = fs::metadata(&exe).map(|m| m.len()).unwrap_or(0);

    let mut rows = Vec::new();
    for (name, dir, _count) in &sets {
        // Una ejecución de calentamiento que no cuenta: carga el .exe y las DLL en
        // la caché de disco. Medimos el arranque "templado" (ver PLAN.md, sección 8).
        let _ = run_once(&exe, dir);
        let mut results = Vec::new();
        for i in 0..runs {
            match run_once(&exe, dir) {
                Some(r) => results.push(r),
                None => eprintln!("  ejecución {i} sin resultado"),
            }
        }
        if results.is_empty() {
            eprintln!("Sin resultados para {name}");
            continue;
        }
        let stat = |f: fn(&Run) -> f64| -> (f64, f64) {
            let mut v: Vec<f64> = results.iter().map(f).collect();
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let median = v[v.len() / 2];
            let p95 = v[((v.len() as f64 * 0.95).ceil() as usize).saturating_sub(1).min(v.len() - 1)];
            (median, p95)
        };
        let ff = stat(|r| r.first_frame);
        let fc = stat(|r| r.first_content);
        let ld = stat(|r| r.listing_done);
        let mem = stat(|r| r.private_ws);
        let ws = stat(|r| r.working_set);
        let row = format!(
            "| {name} | {:.0} / {:.0} | {:.0} / {:.0} | {:.0} / {:.0} | {:.1} / {:.1} | {:.1} |",
            ff.0, ff.1, fc.0, fc.1, ld.0, ld.1, mem.0 / MB, mem.1 / MB, ws.0 / MB
        );
        println!("{row}");
        rows.push(row);
    }

    let mut md = fs::read_to_string(root.join("bench/results.md")).unwrap_or_else(|_| HEADER.to_string());
    md.push_str(&format!(
        "\n## {} — {label}\n\nEjecuciones: {runs} por carpeta (más 1 de calentamiento). Ejecutable: {:.1} MB.\n\n\
         | Archivos | 1.er fotograma ms (mediana / p95) | 1.er contenido ms | Listado completo ms | RAM privada MB | Conjunto de trabajo MB |\n\
         |---|---|---|---|---|---|\n{}\n",
        today(),
        exe_size as f64 / MB,
        rows.join("\n")
    ));
    fs::create_dir_all(root.join("bench")).unwrap();
    fs::write(root.join("bench/results.md"), md).unwrap();
    println!("Guardado en bench/results.md");
}

const MB: f64 = 1024.0 * 1024.0;

const HEADER: &str = "# Resultados del benchmark\n\n\
Generado por `cargo xtask bench`. Tiempos desde que Windows crea el proceso. \
\"RAM privada\" es el conjunto de trabajo privado (la columna Memoria del Administrador de tareas).\n";

fn run_once(exe: &Path, dir: &Path) -> Option<Run> {
    let out = bench_root().join("ultimo.json");
    let _ = fs::remove_file(&out);
    let status = Command::new(exe).arg(dir).arg("--bench-out").arg(&out).status().ok()?;
    if !status.success() {
        return None;
    }
    let json = fs::read_to_string(&out).ok()?;
    Some(Run {
        first_frame: field(&json, "first_frame_ms")?,
        first_content: field(&json, "first_content_ms")?,
        listing_done: field(&json, "listing_done_ms")?,
        private_ws: field(&json, "private_working_set")?,
        working_set: field(&json, "working_set")?,
    })
}

/// Lee un número de nuestro JSON plano. Para un formato que escribimos nosotros,
/// esto es suficiente y evita una dependencia.
fn field(json: &str, key: &str) -> Option<f64> {
    let start = json.find(&format!("\"{key}\":"))? + key.len() + 3;
    let rest = &json[start..];
    let end = rest.find([',', '}'])?;
    rest[..end].trim().parse().ok()
}

/// Fecha de hoy (UTC) como AAAA-MM-DD, sin dependencias: algoritmo "days from civil".
fn today() -> String {
    let days = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64 / 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// `cargo xtask icon`: genera `assets/app.ico` (el icono del .exe) y
/// `assets/app-64.rgba` (el de la ventana) a partir de `assets/app-icon.svg`.
/// Se ejecuta a mano solo si cambia el SVG; los dos archivos van en el repositorio
/// para que compilar no dependa de este paso.
fn icon() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let svg = fs::read_to_string(root.join("assets/app-icon.svg")).expect("leer assets/app-icon.svg");
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default(), &resvg::usvg::Resolvers::default())
        .expect("SVG válido");
    let render = |px: u32| -> Vec<u8> {
        let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px).unwrap();
        let scale = px as f32 / tree.size().width();
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
        // tiny-skia guarda los colores premultiplicados por la opacidad; ICO y la
        // ventana los quieren sin premultiplicar.
        pixmap.pixels().iter().flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        }).collect()
    };

    // ICO con imágenes BMP de 32 bits (sin PNG: así no hace falta un codificador).
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 256];
    let images: Vec<Vec<u8>> = sizes.iter().map(|&s| dib(&render(s), s)).collect();
    let mut ico = Vec::new();
    ico.extend([0u8, 0, 1, 0]);
    ico.extend((sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (s, img) in sizes.iter().zip(&images) {
        let side = if *s >= 256 { 0 } else { *s as u8 }; // 0 significa 256
        ico.extend([side, side, 0, 0]);
        ico.extend(1u16.to_le_bytes()); // planos
        ico.extend(32u16.to_le_bytes()); // bits por píxel
        ico.extend((img.len() as u32).to_le_bytes());
        ico.extend(offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in images {
        ico.extend(img);
    }
    fs::write(root.join("assets/app.ico"), ico).unwrap();
    fs::write(root.join("assets/app-64.rgba"), render(64)).unwrap();
    println!("Generados assets/app.ico y assets/app-64.rgba");
}

/// Imagen BMP "de icono": cabecera, píxeles BGRA de abajo arriba y una máscara
/// de 1 bit (toda a cero: la transparencia la da el canal alfa).
fn dib(rgba: &[u8], s: u32) -> Vec<u8> {
    let mask_row = s.div_ceil(32) * 4;
    let mut v = Vec::new();
    v.extend(40u32.to_le_bytes());
    v.extend((s as i32).to_le_bytes());
    v.extend((2 * s as i32).to_le_bytes()); // alto doble: imagen + máscara
    v.extend(1u16.to_le_bytes());
    v.extend(32u16.to_le_bytes());
    v.extend(0u32.to_le_bytes()); // sin compresión
    v.extend((s * s * 4 + mask_row * s).to_le_bytes());
    v.extend([0u8; 16]);
    for y in (0..s).rev() {
        for x in 0..s {
            let i = ((y * s + x) * 4) as usize;
            v.extend([rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    v.extend(std::iter::repeat_n(0u8, (mask_row * s) as usize));
    v
}
