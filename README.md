# Rust Explorer

Explorador de archivos para Windows 11 escrito en Rust: rápido, ligero, con estética de vidrio
translúcido, iconos propios y (en la Fase 4) un sistema de skins que puede cambiar la distribución.

Estado: **Fase 1 terminada** (esqueleto rápido). Ver [ROADMAP.md](ROADMAP.md) y el plan en [PLAN.md](PLAN.md).

## Requisitos

- Windows 11
- Rust estable con toolchain MSVC (`rustup default stable-x86_64-pc-windows-msvc`)

## Compilar y ejecutar

```powershell
cargo run --release -p rx-app
```

Con una carpeta inicial:

```powershell
cargo run --release -p rx-app -- "C:\Users\Public"
```

El ejecutable queda en `target\release\rust-explorer.exe`.

## Tests

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
```

Los tests de archivos usan carpetas temporales (`tempfile`) y nunca tocan carpetas reales.

## Medir

```powershell
cargo xtask bench --runs 10 --label "descripción del cambio"
```

Crea (la primera vez) carpetas de 100, 5.000 y 50.000 archivos en `%TEMP%\rx-bench`, compila en
release, lanza la app en modo benchmark 10 veces por carpeta (más una de calentamiento) y añade las
medianas y el p95 a [bench/results.md](bench/results.md):

- **1.er fotograma**: desde que Windows crea el proceso hasta que la ventana pinta por primera vez.
- **1.er contenido**: hasta el primer fotograma con filas de la carpeta.
- **Listado completo**: hasta tener todas las entradas.
- **RAM privada**: conjunto de trabajo privado (la columna "Memoria" del Administrador de tareas).

Para comparar con el backend wgpu: `cargo build --release -p rx-app --features wgpu`.

## Atajos de teclado

| Atajo | Acción |
|---|---|
| Alt+← / Alt+→, botones laterales del ratón | Atrás / adelante |
| Alt+↑, Retroceso | Subir a la carpeta superior |
| F5 | Actualizar |
| Ctrl+L, Alt+D, F4 | Escribir una ruta en la barra de direcciones |
| ↑ ↓ Inicio Fin RePág AvPág | Mover la selección (con Mayús, ampliar) |
| Ctrl+A | Seleccionar todo |
| Intro, doble clic | Abrir (carpeta: entrar; archivo: app predeterminada) |
| Esc | Quitar la selección |
| Ctrl+C / Ctrl+X / Ctrl+V | Copiar / cortar / pegar archivos (compatible con el Explorador) |
| F2 | Cambiar nombre (Intro confirma, Esc cancela) |
| Supr | Enviar a la papelera |
| Mayús+Supr | Eliminar definitivamente (pide confirmación) |
| Ctrl+Mayús+N | Nueva carpeta |
| Ctrl+Z | Deshacer el último renombrado, movimiento o carpeta creada |
| Arrastrar | Sobre una carpeta: mismo disco mueve, otro disco copia; Ctrl copia, Mayús mueve |
| Ctrl+T / Ctrl+W | Nueva pestaña / cerrar pestaña |
| Ctrl+Tab / Ctrl+Mayús+Tab | Pestaña siguiente / anterior |
| Clic central en una carpeta | Abrirla en una pestaña nueva |
| Ctrl+F, Ctrl+E, F3 | Buscar (al escribir filtra; Intro busca en subcarpetas) |
| Ctrl+H | Mostrar u ocultar archivos ocultos |
| Alt+P | Panel de vista previa |
| Ctrl+Mayús+6 / 5 / 2 | Vista de detalles / lista / iconos grandes |
| Escribir letras | Saltar al primer nombre que empiece así |
| Clic derecho | Menú con extraer, comprimir, abrir con, propiedades y «Más opciones» (menú de Windows) |
| Doble clic en RAR/ZIP/7z | Ver el contenido dentro del explorador |

## Estructura

| Carpeta | Qué hay |
|---|---|
| `crates/rx-core` | Núcleo sin interfaz ni `unsafe`: listado, ordenación, navegación |
| `crates/rx-win` | Única capa FFI con Win32/Shell/DWM (todo el `unsafe`, documentado) |
| `crates/rx-skin` | Formato de skins: lectura, herencia y catálogo (sin `unsafe`) |
| `crates/rx-app` | La aplicación egui: estado, hilos de fondo y vistas |
| `xtask` | Benchmark y carpetas de prueba |
| `assets/icons` | Iconos SVG propios |
| `skins` | Las seis skins incluidas (formato en [SKINS.md](SKINS.md)) |

## Privacidad

Sin telemetría ni conexiones de red propias.

## Licencia

MIT o Apache-2.0, a tu elección. Los iconos de `assets/icons` son diseño propio del proyecto, con la
misma licencia.
