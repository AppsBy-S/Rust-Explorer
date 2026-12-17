# Rust Explorer

Explorador de archivos para Windows 11 escrito en Rust: rápido, ligero, con estética de vidrio
translúcido (Mica y Acrylic), iconos propios y skins que pueden cambiar hasta la distribución de la ventana.

![Rust Explorer con la skin Cristal](docs/capturas/cristal.png)

## Qué hace

- **Rápido**: la ventana aparece en unos 110 ms, una carpeta de 50.000 archivos se lista en unos 200 ms
  sin bloquear nada, y usa unos 80 MB de RAM. La interfaz nunca lee el disco: todo va en hilos de fondo.
  Las medidas de cada fase están en [bench/results.md](bench/results.md).
- **Pestañas**, vistas **Detalles / Lista / Iconos** con miniaturas y **panel de vista previa**.
- **Búsqueda** instantánea en la carpeta y recursiva en subcarpetas. Las carpetas **se actualizan solas**.
- **Copiar, mover, renombrar y eliminar** con progreso, cancelación, conflictos y **Ctrl+Z**. Lo que se
  elimina va **a la papelera**; el borrado definitivo es solo con Mayús+Supr y pide confirmación.
  Arrastrar y soltar y portapapeles compatibles con el Explorador de Windows.
- **Comprimidos**: doble clic en un **RAR, ZIP, 7z o TAR** para ver su contenido, «Extraer en…» y
  «Comprimir en ZIP». Usa el `tar.exe` que trae Windows, así que no añade peso al programa.
- **Clic derecho** con las opciones habituales y **«Más opciones»**: el menú de Windows con lo que añaden
  otros programas. También **Abrir con** y **Propiedades** de Windows.
- **Skins** con recarga en caliente: colores, fuentes, materiales, iconos, atajos (incluido un modo vim)
  y tres distribuciones (clásica, columnas tipo Miller y mínima). Cómo hacer la tuya: [SKINS.md](SKINS.md).
- **Opcional y reversible**: que Win+E y abrir carpetas usen Rust Explorer (Aspecto → Integración con
  Windows). Solo toca claves de tu usuario, y el desinstalador lo quita.
- **Sin telemetría** ni conexiones de red.

| Terminal | Columnas | Synthwave |
|---|---|---|
| ![Skin Terminal](docs/capturas/terminal.png) | ![Skin Columnas](docs/capturas/columnas.png) | ![Skin Synthwave](docs/capturas/synthwave.png) |

## Instalar

Descarga la última versión en [Releases](https://github.com/AppsBy-S/Rust-Explorer/releases):

- **Instalador** (`RustExplorer-…-instalador.exe`): se instala solo para tu usuario, sin permisos de
  administrador, con acceso en el menú Inicio y desinstalador.
- **Portable** (`RustExplorer-…-portable.zip`): descomprímelo y ejecuta `rust-explorer.exe`.

Requiere Windows 11 de 64 bits. Como el ejecutable no está firmado, SmartScreen puede avisar la primera
vez: «Más información → Ejecutar de todas formas».

**Si la ventana se queda en blanco**: algunos drivers de OpenGL fallan (por ejemplo, a veces tras
suspender el equipo). Abre «Rust Explorer (modo compatible)» desde el menú Inicio (o ejecuta
`rust-explorer.exe --compatible`) y, si va bien, activa Aspecto → «Modo de dibujo compatible» para que
sea siempre así. Dibuja con DirectX: arranca más lento y usa unos 50 MB más.

Tus ajustes se guardan en `%APPDATA%\Rust Explorer\settings.toml` y tus skins en
`%APPDATA%\Rust Explorer\skins`. Desinstalar no los borra.

## Atajos de teclado

| Atajo | Acción |
|---|---|
| Alt+← / Alt+→, botones laterales del ratón | Atrás / adelante |
| Alt+↑, Retroceso | Subir a la carpeta superior |
| F5 | Actualizar |
| Ctrl+L, Alt+D, F4 | Escribir una ruta en la barra de direcciones |
| ↑ ↓ Inicio Fin RePág AvPág | Mover la selección (con Mayús, ampliar) |
| Ctrl+A | Seleccionar todo |
| Intro, doble clic | Abrir (carpeta: entrar; archivo: app predeterminada; comprimido: ver dentro) |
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

Con el preajuste de teclas **vim** (skin Columnas): `j`/`k` bajar y subir, `h`/`l` salir y entrar,
`g`/`G` principio y final, `/` buscar, `:` barra de direcciones.

## Compilar desde el código

Requisitos: Windows 11 y Rust estable con toolchain MSVC
(`rustup default stable-x86_64-pc-windows-msvc`). El SDK de Windows (que instala Visual Studio Build
Tools) aporta `rc.exe` para el icono del ejecutable.

```powershell
cargo run --release -p rx-app
```

Con una carpeta inicial o una skin:

```powershell
cargo run --release -p rx-app -- "C:\Users\Public" --skin terminal
```

El ejecutable queda en `target\release\rust-explorer.exe`.

### Tests

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
```

Los tests de archivos usan carpetas temporales (`tempfile`) y nunca tocan carpetas reales. Los de la
integración con Windows escriben en una clave de prueba (`HKCU\Software\Rust Explorer Test`) que borran
al terminar, nunca en `Software\Classes`.

### Medir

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

El ejecutable lleva los dos motores de dibujo: OpenGL por defecto y wgpu/DirectX en modo compatible.
Para medir wgpu: `cargo build --release -p rx-app --features wgpu` hace que arranque siempre con él.

### Instalador y releases

`.github/workflows/release.yml` compila y pasa los tests y clippy en cada cambio. Al subir una etiqueta
`v*` genera además el instalador con [Inno Setup](https://jrsoftware.org/isinfo.php)
(`installer/rust-explorer.iss`) y el zip portable, prueba que se instala y desinstala en silencio y crea
la release con los dos archivos.

El icono sale de `assets/app-icon.svg` con `cargo xtask icon`.

## Estructura

| Carpeta | Qué hay |
|---|---|
| `crates/rx-core` | Núcleo sin interfaz ni `unsafe`: listado, ordenación, búsqueda, operaciones, comprimidos |
| `crates/rx-win` | Única capa FFI con Win32/Shell/DWM (todo el `unsafe`, documentado) |
| `crates/rx-skin` | Formato de skins: lectura, herencia y catálogo (sin `unsafe`) |
| `crates/rx-app` | La aplicación egui: estado, hilos de fondo y vistas |
| `xtask` | Benchmark, carpetas de prueba e icono |
| `installer` | Script del instalador y notas de la release |
| `assets` | Icono de la app e iconos SVG propios |
| `skins` | Las seis skins incluidas (formato en [SKINS.md](SKINS.md)) |

El plan original está en [PLAN.md](PLAN.md) y el estado de cada fase en [ROADMAP.md](ROADMAP.md).

## Privacidad

Sin telemetría ni conexiones de red propias.

## Licencia

MIT o Apache-2.0, a tu elección. El icono y los iconos de `assets` son diseño propio del proyecto, con
la misma licencia.
