# Rust Explorer — Plan (Fase 0)

> Estado: **aprobado** el 17 de diciembre de 2026 (egui + glow, alternativas de la sección 8, licencia MIT/Apache-2.0).
> Fecha: 17 de diciembre de 2026. Toolchain detectado: Rust 1.99.0 estable, `x86_64-pc-windows-msvc`.

Este documento explica **qué** vamos a construir y **por qué** cada decisión. Está pensado
para que aprendas el razonamiento, no solo el resultado.

---

## 1. Elección del framework de interfaz

### Comparación

| Criterio | egui / eframe | iced | Slint |
|---|---|---|---|
| **Rendimiento en reposo** | Muy bueno: modo inmediato, pero solo redibuja cuando hay eventos (0 % de CPU en reposo). | Bueno: modo retenido (arquitectura Elm), redibuja por mensajes. | Muy bueno: modo retenido con propiedades reactivas; redibuja solo lo que cambia. |
| **Listas de 50.000 filas** | Trivial: `ScrollArea::show_rows` solo pide las filas visibles. | No trae lista virtualizada propia; hay que escribirla (widget a medida). | `ListView` ya virtualiza. |
| **Skins que cambian la DISTRIBUCIÓN** | Excelente: la interfaz es código Rust que se ejecuta cada fotograma, así que basta con elegir otra función de dibujo según la skin. La recarga en caliente del TOML es natural. | Posible, pero cada distribución es un árbol de widgets tipado; más código repetido. | Las distribuciones viven en archivos `.slint` compilados. Cambiarlas en tiempo de ejecución exige el intérprete de Slint (más peso y más complejidad). |
| **Ventana transparente (Mica/Acrylic)** | Sí (`transparent: true` + fondo de panel transparente). Funciona bien con el backend OpenGL (`glow`). Con `wgpu` en DX12 la transparencia con DWM es menos fiable. | Sí con `wgpu`, con las mismas reservas en Windows. | Posible, pero hay poca documentación para Windows; una discusión abierta sobre ventanas transparentes sigue sin respuesta. |
| **Texto nítido** | Su punto más débil: antialiasing en escala de grises, sin subpíxel ni *hinting* de ClearType. Se ve bien a 125–150 % de escala; a 100 % es algo más suave que el Explorador. | Correcto (cosmic-text). | El mejor de los tres con el renderizador Skia. |
| **Madurez** | La más usada en Rust; API estable en la práctica, ecosistema enorme (egui_extras, AccessKit para accesibilidad). | Todavía cambia de API entre versiones. | 1.x estable y con empresa detrás; licencia dual (GPLv3 o licencia libre de regalías con atribución). |
| **Curva de aprendizaje** | La más baja: "dibuja lo que hay en el estado". | Media-alta (arquitectura Elm, mensajes). | Media: hay que aprender el lenguaje `.slint`. |

### Recomendación: **egui / eframe, con el backend `glow` (OpenGL)**

Por qué:

1. **Las skins con distintas distribuciones son el requisito más difícil**, y egui es el único
   donde eso es casi gratis: cada distribución (`clasica`, `columnas`, `minimal`) es una función
   Rust, y la skin solo decide cuál llamar y con qué parámetros. Leer el TOML de nuevo y ver el
   cambio en el siguiente fotograma no necesita ninguna maquinaria especial.
2. **La lista virtualizada viene hecha** y es la pieza que más importa para el rendimiento.
3. **Backend `glow` en vez de `wgpu`**: el prompt menciona wgpu, pero para esta app propongo
   empezar con OpenGL por tres motivos que mediremos en la Fase 1:
   - arranca más rápido (inicializar wgpu/DX12 puede costar 100–200 ms, la mitad del presupuesto),
   - usa menos RAM (wgpu reserva varias decenas de MB),
   - la transparencia con Mica funciona de forma más fiable.
   Si las medidas dicen lo contrario, cambiar es una línea en `Cargo.toml`.

Contras que aceptamos:

- **El texto será algo menos nítido que el nativo a escala 100 %.** Mitigación: Segoe UI Variable
  cargada desde el sistema, tamaños enteros en píxeles y probar la opción de redondeo de egui.
  Si tras la Fase 1 no te convence, es el momento de reconsiderar (antes de escribir las skins).
- Aspecto no nativo: aquí es una ventaja, porque queremos identidad propia.

---

## 2. Arquitectura

### Idea central: la interfaz nunca toca el disco

```
                    ┌──────────────────────────────┐
  ratón/teclado ──► │  Hilo de UI (egui, 1 hilo)   │ ◄── redibujo solo si hay cambios
                    │  AppState + dibujo por skin  │
                    └───────┬──────────────▲───────┘
                 Comandos   │              │  Eventos (resultados parciales)
            (canal crossbeam)              │  + ctx.request_repaint()
                    ┌───────▼──────────────┴───────┐
                    │  Trabajadores en segundo plano│
                    │  listado · miniaturas · iconos│
                    │  búsqueda · operaciones · notify│
                    └──────────────────────────────┘
```

- El hilo de UI **solo** lee el estado y envía comandos (por ejemplo `Listar(ruta, generación)`).
- Los trabajadores devuelven eventos en lotes (por ejemplo, 2.000 entradas cada vez) y despiertan
  la UI con `request_repaint()`. Así una carpeta de 50.000 archivos aparece "en streaming".
- **Número de generación**: cada navegación incrementa un contador. Si llegan resultados de una
  carpeta que ya no estás viendo, se descartan. Es la forma sencilla de "cancelar" sin carreras.
- No uso `tokio`: casi todo es E/S de disco bloqueante, donde los hilos normales (y `rayon` para
  trabajo en paralelo) son más simples y más ligeros que un runtime asíncrono.

### Módulos (un *crate* por capa en un workspace de Cargo)

| Crate | Responsabilidad | Depende de UI | `unsafe` |
|---|---|---|---|
| `rx-core` | Sistema de archivos: listado, entradas compactas, ordenación natural, operaciones (copiar/mover/renombrar/papelera), cola de trabajos, deshacer, búsqueda, vigilancia con `notify`. | No | No |
| `rx-win` | **Única capa FFI con Win32/Shell.** Unidades, carpetas conocidas, nombres de tipo, abrir con la app predeterminada, miniaturas nativas, backdrop de DWM, menú contextual nativo, arrastrar y soltar OLE, registro (Fase 5). | No | Sí, aislado y documentado |
| `rx-skin` | Formato `skin.toml`: tipos `serde`, validación, herencia entre skins, recarga en caliente. | No | No |
| `rx-app` | El ejecutable: `AppState`, pestañas, historial, atajos, y las tres distribuciones de dibujo. | Sí (egui) | No |
| `xtask` | Herramientas de desarrollo: benchmark y generador de carpetas de prueba. | No | No |

Separar en crates obliga a que el núcleo no sepa nada de la interfaz: se puede probar con
`cargo test` sin abrir ventanas, y compila más rápido al cambiar solo la UI.

### Estado de la app (`rx-app`)

- `AppState { tabs, active_tab, settings, skin, clipboard, op_queue_view, toasts }`
- `Tab { location, history (atrás/adelante), listing, selection, sort, view_mode, filter }`
- `Listing { generation, entries: Vec<Entry>, order: Vec<u32>, complete: bool }`
  - Se ordena un vector de índices (`order`), no las entradas, para que ordenar 50.000 filas
    sea barato y la selección no se pierda.
- `Entry` compacta (~48 bytes): nombre, tamaño, fecha, atributos, tipo. 50.000 entradas ≈ 3 MB.

---

## 3. Crates y por qué

| Crate | Uso | Comentario |
|---|---|---|
| `eframe` / `egui` (+ `egui_extras`) | Interfaz | Ver sección 1. |
| `windows` | Win32/Shell/DWM/COM | Crate oficial de Microsoft. |
| `window-vibrancy` | Mica/Acrylic | Funciona con cualquier ventana con *raw window handle*. Lo usaremos para empezar; si necesitamos más control (Mica Alt, cambio en vivo) llamamos a `DwmSetWindowAttribute` directamente desde `rx-win`. |
| **`std::fs::read_dir` en vez de `jwalk` para listar una carpeta** | Listado | **Cambio justificado:** `jwalk` paraleliza recorridos *recursivos*; para una sola carpeta no aporta nada, porque Windows entrega la carpeta de forma secuencial. Además, en Windows `read_dir` ya trae tamaño y fechas en la misma llamada (`FindNextFileW`), sin una consulta extra por archivo. Si en la Fase 1 hace falta más, usaremos `FindFirstFileExW` con `FIND_FIRST_EX_LARGE_FETCH`. |
| `jwalk` | Búsqueda recursiva y tamaños de carpeta | Aquí sí brilla. |
| `notify` | Vigilancia en vivo | Con *debounce* para no inundar la UI. |
| `trash` | Papelera | Usa la API del shell de Windows por debajo. |
| `resvg` + `tiny-skia` | Iconos SVG → texturas | Se rasterizan bajo demanda por tamaño y se guardan en caché. |
| `serde` + `toml` | Configuración y skins | `toml` da posiciones de error (línea/columna) para mostrarlas al editar skins. |
| `crossbeam-channel`, `rayon` | Concurrencia | Canales y paralelismo sin runtime async. |
| `tempfile` (solo tests) | Carpetas temporales | Ningún test toca tus carpetas reales. |

Sin crates de red: lo comprobaremos con `cargo tree` en cada fase (sin `reqwest`, `ureq`, `hyper`…).

---

## 4. Estructura de carpetas

```
Rust Explorer/
├─ Cargo.toml              # workspace
├─ README.md               # compilar, ejecutar, medir
├─ ROADMAP.md              # estado de cada fase
├─ PLAN.md                 # este documento
├─ SKINS.md                # formato de skins (Fase 4)
├─ crates/
│  ├─ rx-core/   src/{listing.rs, entry.rs, sort.rs, ops/, undo.rs, search.rs, watch.rs}  tests/
│  ├─ rx-win/    src/{lib.rs, shell.rs, drives.rs, backdrop.rs, thumbs.rs, ctxmenu.rs, dnd.rs, registry.rs}
│  ├─ rx-skin/   src/{model.rs, load.rs, inherit.rs, hot_reload.rs}
│  └─ rx-app/    src/{main.rs, state.rs, workers.rs, keys.rs, layouts/{clasica.rs, columnas.rs, minimal.rs}, widgets/}
├─ xtask/                  # cargo xtask bench | cargo xtask gen-fixtures
├─ assets/
│  ├─ icons/               # set propio en SVG (ver sección 6)
│  └─ fonts/               # solo fuentes con licencia libre (OFL)
├─ skins/
│  ├─ cristal/skin.toml
│  ├─ terminal/skin.toml
│  ├─ columnas/skin.toml
│  ├─ synthwave/skin.toml
│  ├─ nordica/skin.toml
│  └─ papel/skin.toml
└─ bench/results.md        # historial de medidas por fase
```

---

## 5. Formato de skin (borrador)

Cada skin es una carpeta en `skins/` con un `skin.toml` y recursos opcionales (fuentes,
iconos, `preview.png`). Una skin puede **heredar** de otra y cambiar solo lo que necesite.

```toml
format = 1                    # versión del formato, para poder evolucionarlo

[meta]
name = "Cristal"
author = "AppsBy-S"
description = "Vidrio translúcido al estilo Windows 11"
extends = ""                  # p. ej. "cristal" para heredar y sobrescribir

[layout]
kind = "clasica"              # clasica | columnas | minimal
command_bar = true
sidebar = true
sidebar_width = 240
preview_pane = false
status_bar = true
density = "normal"            # compacta | normal | amplia
row_height = 28
default_view = "detalles"     # detalles | lista | iconos

[window]
material = "mica"             # mica | acrylic | solido
theme = "sistema"             # sistema | claro | oscuro
tint_opacity = 0.55           # 0 = transparente … 1 = opaco (el deslizador de Ajustes)

[fonts]
ui   = { family = "Segoe UI Variable", size = 14 }
mono = { family = "Cascadia Mono", size = 13 }
# o bien: ui = { file = "fonts/MiFuente.ttf", size = 14 }  (ruta relativa a la skin)

[colors.oscuro]
tint      = "#1C1F26"
text      = "#ECECEF"
text_dim  = "#9A9CA5"
accent    = "#4CC2FF"
selection = "#4CC2FF33"       # #RRGGBBAA
hover     = "#FFFFFF10"
panel     = "#FFFFFF08"
border    = "#FFFFFF14"

[colors.claro]
tint      = "#F3F4F8"
text      = "#1B1B1F"
# …mismas claves

[shape]
radius = 8
radius_small = 4
spacing = 6
padding = 10
border_width = 1

[icons]
set = "rx"                    # rx (SVG propios) | ascii | nerd
[icons.colors]                # color por familia de archivo
folder = "#F5C04A"
image = "#3DDC97"
video = "#B48CFF"
audio = "#FF7AB6"
code = "#4CC2FF"
document = "#6FA8FF"
archive = "#FFA94D"
executable = "#FF6B6B"
generic = "#A0A4AE"

[effects]
animations = true
animation_ms = 120
cursor = "barra"              # barra | bloque
crt = { enabled = false, scanlines = 0.15, glow = 0.25 }

[keys]
preset = "estandar"           # estandar | vim (h/j/k/l, / y :)
```

Reglas de la recarga en caliente:

- `notify` vigila la carpeta de la skin activa; se recarga 150 ms después del último cambio.
- Si el TOML tiene un error, **se mantiene la skin anterior** y se muestra un aviso con la línea y
  columna del error. Nunca te quedas con una ventana rota.
- Las claves que falten toman el valor de la skin padre o del valor por defecto.

---

## 6. Iconos

- **Iconos de tipo de archivo: diseño propio en SVG**, en un estilo coherente (hoja con esquina
  doblada y glifo de familia, carpeta con dos tonos). Licencia: la misma que el proyecto.
  Familias: carpeta, imagen, vídeo, audio, código, documento, hoja de cálculo, presentación, PDF,
  texto, comprimido, ejecutable, acceso directo, disco, red, y uno genérico de respaldo.
  El color viene de la skin (`[icons.colors]`), así una sola forma sirve para todas las skins.
- **Iconos de interfaz (atrás, copiar, pegar, ajustes…)**: en la Fase 1 también son diseño propio
  (trazo redondeado de 2 px, mismo estilo que los de archivo). Si hacen falta muchos más, la
  alternativa sigue siendo [Lucide](https://lucide.dev), con licencia ISC.
- **Terminal**: ASCII por defecto; Nerd Font opcional si la tienes instalada (no la incluyo para no
  inflar el ejecutable).

---

## 7. Benchmark reproducible

`cargo xtask bench` hará, sin tocar tus carpetas:

1. Genera en `%TEMP%\rx-bench\` carpetas de 100, 5.000 y 50.000 archivos vacíos (con semilla fija).
2. Lanza `rust-explorer.exe --bench <carpeta>` 10 veces. En modo bench la app registra:
   - **t_ventana**: desde el inicio del proceso hasta el primer fotograma presentado,
   - **t_contenido**: hasta el primer fotograma con filas reales,
   - **t_listado**: hasta tener la carpeta completa,
   - **RAM**: *private working set* (`GetProcessMemoryInfo`) tras 2 s estable,
   y se cierra sola.
3. Escribe mediana y p95 en `bench/results.md` con la fecha y la fase.

Las medidas se tomarán en compilación `release` con `lto = "thin"` y `codegen-units = 1`.

---

## 8. Avisos: requisitos poco realistas o caros (y alternativas)

1. **Deslizador de "cantidad de desenfoque".** Windows **no permite** a las apps ajustar el radio
   de desenfoque de Mica ni de Acrylic: lo fija el sistema. **Alternativa:** el deslizador controlará
   la opacidad del tinte que pintamos encima (de "transparente" a "translúcido" a casi opaco), y el
   selector de material elige Mica (desenfoque suave del fondo de escritorio), Acrylic (desenfoque
   fuerte de lo que hay detrás) o sólido. Un desenfoque propio de verdad exigiría capturar la
   pantalla, algo lento y poco fiable; no lo recomiendo.
2. **Arranque en frío < 300 ms.** Alcanzable en arranque "templado" (el ejecutable ya en caché de
   disco). Justo tras reiniciar el PC, la inicialización del driver de GPU puede pasar de 300 ms por
   sí sola. **Propuesta:** el objetivo de 300 ms se mide en arranque templado, y el arranque frío real
   se mide y se informa aparte, sin objetivo estricto.
3. **< 80 MB de RAM.** Realista con `glow`, con caché de miniaturas limitada (LRU) y sin precargar
   fuentes grandes. Con `wgpu` sería ajustado. La métrica será el *private working set*.
4. **Win+E y "abrir carpetas" con mi explorador.** No hay API oficial para sustituir el Explorador.
   Se hace con claves de registro no documentadas en `HKCU` que una actualización de Windows puede
   romper, y que pueden afectar a otras apps que abren carpetas. **Propuesta:** solo en `HKCU` (sin
   administrador), con copia de seguridad de los valores previos, botón de revertir y aviso claro.
   Se queda en la Fase 5, opcional, como pediste.
5. **Menú contextual nativo ("Más opciones").** Hacible con `IContextMenu` (COM), pero carga
   extensiones del shell de terceros dentro de nuestro proceso: una extensión mal hecha puede colgar
   o cerrar la app y subir la RAM. **Alternativa a valorar en la Fase 5:** cargarlo en un proceso
   auxiliar aparte. Coste alto en ambos casos.
6. **Arrastrar y soltar hacia y desde otras apps.** Soltar archivos *en* la app es fácil (winit lo
   trae). Arrastrar *desde* la app a otras requiere implementar `IDropSource`/`IDataObject` de OLE a
   mano y desactivar el manejo de winit. Coste medio-alto; lo haré al final de la Fase 2.
7. **Tamaños de carpeta.** Calcularlos es recorrer todo el árbol: caro en discos grandes y de red.
   **Propuesta:** desactivado por defecto, bajo demanda o como opción, siempre en segundo plano y
   cancelable.
8. **Columna "Tipo" igual que Windows** ("Documento de texto"). Requiere consultar al shell; lo haré
   una vez por extensión y lo guardaré en caché, así cuesta casi nada.
9. **Miniaturas.** Propongo usar las miniaturas nativas de Windows (`IShellItemImageFactory`) en vez
   de decodificar imágenes en Rust: aprovechan la caché del sistema, cubren vídeo y PDF, y no añaden
   decodificadores al binario. Siempre en un hilo de fondo con su propia inicialización COM.
10. **Efecto CRT.** Un shader de verdad es posible con un *callback* de OpenGL, pero añade
    complejidad. **Propuesta:** versión ligera (líneas de barrido y viñeta dibujadas con egui),
    desactivada por defecto.
11. **Distribuciones totalmente libres desde TOML.** Las tres distribuciones (`clasica`, `columnas`,
    `minimal`) serán código Rust con parámetros en el TOML. Inventar un lenguaje de maquetación
    completo para TOML sería un proyecto en sí mismo; lo dejo fuera salvo que lo quieras.
12. **Fuentes.** Segoe UI y Cascadia se cargan desde `C:\Windows\Fonts` (no se redistribuyen). Para
    Papel (serif) usaré una fuente con licencia OFL incluida en la skin.

---

## 9. Calendario de fases y medidas objetivo

| Fase | Entrega | Medida al cerrar |
|---|---|---|
| 1 | Esqueleto rápido | arranque, listado de 50.000 archivos, RAM |
| 2 | Operaciones de archivos | velocidad de copia frente a Explorador, RAM durante cola |
| 3 | Comodidad | RAM con 3 pestañas y miniaturas, tiempo de búsqueda |
| 4 | Skins | coste de cambiar de skin y de recarga en caliente |
| 5 | Integración con Windows | arranque con el menú nativo cargado |

Cada fase: compila, `cargo test`, `cargo clippy`, benchmark, commit y resumen antes de seguir.

---

## 10. Decisiones que necesito de ti

1. ¿Apruebas **egui/eframe con backend `glow`**? (Alternativa: Slint si el texto nítido pesa más que
   las skins con distribución.)
2. ¿Aceptas las alternativas de la sección 8, sobre todo el deslizador sin control de desenfoque y
   la medida de arranque en templado?
3. Licencia del proyecto para cuando se suba a GitHub: propongo **MIT o Apache-2.0** (doble, lo
   habitual en Rust).
