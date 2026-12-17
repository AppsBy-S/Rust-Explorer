# Rust Explorer — Hoja de ruta

| Fase | Contenido | Estado |
|---|---|---|
| 0 | Plan: arquitectura, framework, carpetas, formato de skin | ✅ Aprobada ([PLAN.md](PLAN.md)) |
| 1 | Esqueleto rápido: ventana con vidrio, panel lateral, migas de pan, vista de detalles virtualizada, navegación, barra de estado | ✅ Terminada (ver abajo) |
| 2 | Operaciones de archivos: copiar/cortar/pegar, renombrar, papelera, cola en segundo plano, arrastrar y soltar, deshacer | ✅ Terminada (ver abajo) |
| 3 | Comodidad: pestañas, vistas, miniaturas, vista previa, búsqueda, ocultos, atajos, vigilancia en vivo | ✅ Terminada (ver abajo) |
| 4 | Skins: formato, recarga en caliente, distribuciones clasica/columnas/minimal, 6 skins incluidas, `SKINS.md` | ✅ Terminada (ver abajo) |
| 5 | Integración con Windows (opcional y reversible): menú nativo, abrir con, propiedades, Win+E | ✅ Terminada (ver abajo) |
| + | Comprimidos: ver por dentro RAR/ZIP/7z/TAR, extraer y comprimir en ZIP | ✅ Terminada (ver abajo) |

## Fase 1 — resultado

Hecho:

- Ventana con Mica (también Mica Alt, Acrylic y sólido), tinte con opacidad ajustable en vivo,
  tema claro/oscuro que sigue al sistema o se fuerza, animaciones desactivables (ventana "Aspecto").
- Panel lateral: Inicio, Acceso rápido (carpetas conocidas reales, aunque estén movidas a otro disco),
  Este equipo y unidades.
- Barra de direcciones con migas de pan (las rutas largas se pliegan en "…") y modo de edición de texto.
- Vista de detalles virtualizada (nombre, fecha, tipo, tamaño), columnas ordenables y redimensionables,
  orden natural como Windows, carpetas primero.
- Listado en un hilo de fondo con resultados por lotes; cancelación por generación al navegar.
- Atrás / adelante / subir / actualizar, doble clic o Intro para abrir, selección múltiple con Ctrl y Mayús.
- Barra de estado con elementos, ocultos, selección y tiempo de listado.
- 25 iconos SVG propios con color por familia de archivo.
- Benchmark reproducible (`cargo xtask bench`).

Medidas (mediana): primer fotograma 107 ms, contenido de 50.000 archivos en 185 ms, RAM 80–84 MB.
Detalles y análisis en [bench/results.md](bench/results.md).

Decisión sobre la RAM (17/12/2026): se mantiene OpenGL. El objetivo pasa a ser "unos 80 MB", porque
unos 60 MB son el coste fijo de abrir un contexto OpenGL. Se descartó probar Direct3D 11 o el dibujo por CPU.

## Fase 2 — resultado

Hecho:

- Barra de comandos: Nueva carpeta, Cortar, Copiar, Pegar, Cambiar nombre, Eliminar y Deshacer.
- Copiar, cortar y pegar con el portapapeles de Windows: se puede copiar en el Explorador y pegar aquí, y al revés.
- Renombrar en la propia fila (F2), con el nombre seleccionado sin la extensión. Valida nombres no válidos en Windows.
- Supr envía a la papelera. Mayús+Supr borra definitivamente, tras una confirmación con "Cancelar" por defecto.
- Cola de operaciones en dos hilos: uno para las largas (copiar, mover, borrar) y otro para las rápidas
  (renombrar, crear, deshacer), para que un renombrado no espere a una copia de 10 GB.
- Panel de progreso con barra, "x de y" y botón de cancelar. La cancelación corta también a mitad de un archivo
  y no deja copias a medias.
- Conflictos: Reemplazar (el archivo existente va a la papelera, no se pierde), Conservar ambos ("nombre (2)")
  u Omitir, con "hacer lo mismo con todos".
- Deshacer (Ctrl+Z) para renombrar, mover y crear carpeta. Deshacer "crear" manda la carpeta a la papelera.
  Si el disco ha cambiado entretanto (alguien creó otro archivo con ese nombre), no deshace y avisa.
- Arrastrar y soltar: sobre una carpeta de la lista o del panel lateral (mismo disco mueve, otro disco copia,
  Ctrl copia, Mayús mueve), desde otras apps a la carpeta actual, y desde la lista hacia otras apps.
- 18 tests nuevos (16 del núcleo en carpetas temporales con papelera simulada, 2 de la copia nativa).

Decisiones:

- **Papelera sin el crate `trash`**: está sin mantenimiento. Usamos directamente `IFileOperation` de Windows,
  que es lo mismo que hace ese crate por dentro, con una bandera extra (`FOF_WANTNUKEWARNING`) para que
  Windows avise si algo no cabe en la papelera, en vez de borrarlo para siempre en silencio.
- **Copia con `CopyFileExW`** (la de Windows) en lugar de leer y escribir a mano: conserva atributos y fechas,
  es más rápida en red y permite cancelar a mitad de archivo.

Probado a mano: F2 y renombrar en la fila. Pendiente de probar por el usuario: clics en la barra de comandos,
arrastrar y soltar, portapapeles con el Explorador, papelera y el diálogo de conflictos (no los automatizo para no
tocar la papelera ni el portapapeles reales).

Medidas (mediana): sin cambios respecto a la Fase 1 (primer fotograma 106–110 ms, 50.000 archivos en 187 ms,
RAM 81–84 MB).

Resuelto en la Fase 3: la carpeta se vigila en vivo y se recarga sola sin parpadear.

## Fase 3 — resultado

- **Pestañas** (Ctrl+T, Ctrl+W, Ctrl+Tab, clic central en una carpeta). La tira solo aparece con dos o más.
  Solo la pestaña visible lista y vigila su carpeta; al volver a una, se refresca sin parpadeo.
- **Vistas** de detalles, lista e iconos grandes (botones a la derecha de la barra de comandos y
  Ctrl+Mayús+6/5/2). Las flechas se mueven por la cuadrícula.
- **Miniaturas** de imágenes y vídeos con `IShellItemImageFactory` (la misma caché que usa el Explorador, así
  que no duplicamos trabajo ni disco). Dos hilos COM, se piden primero las visibles y se guardan 256 texturas
  (LRU), unos 10 MB de GPU como mucho.
- **Panel de vista previa** (Alt+P): imagen grande, texto o código (primeros 64 KB, UTF-8 o UTF-16) y metadatos.
  Los archivos binarios no se intentan mostrar.
- **Búsqueda**: al escribir, filtra la carpeta al instante (sin distinguir mayúsculas ni tildes; la ñ sigue
  siendo ñ). Con Intro busca en todas las subcarpetas en segundo plano, con un recorredor paralelo propio
  (2–4 hilos) que salta enlaces y puntos de montaje para no entrar en bucles. Ctrl+F, Ctrl+E y F3 ponen el
  cursor en la caja. Navegar a otra carpeta cancela la búsqueda.
- **Archivos ocultos**: botón del ojo o Ctrl+H.
- **Escribir para saltar**: teclear el principio de un nombre selecciona el primero que coincide.
- **Vigilancia en vivo** con el crate `notify` (usa `ReadDirectoryChangesW`), no recursiva y solo de la carpeta
  visible. Los avisos se agrupan 250 ms y la recarga es "suave": el listado nuevo se llena aparte y sustituye
  al visible al terminar, conservando selección y desplazamiento.

Probado a mano en una carpeta temporal: un archivo creado desde fuera aparece solo, el filtro, la búsqueda
recursiva (encuentra `Proyecto\src\main.rs`), la vista de iconos con miniaturas y el panel de vista previa.

Medidas (mediana): primer fotograma 109–114 ms, 50.000 archivos completos en 198 ms, RAM 81–84 MB.

## Fase 4 — resultado

- **Nuevo crate `rx-skin`** (sin `unsafe` ni interfaz): lee `skin.toml` con `serde` + `toml`, aplica la herencia
  (`extends`, hasta 8 niveles, con detección de bucles) y rellena lo que falte con los valores de Cristal. Una
  clave mal escrita es un error con línea y columna, no se ignora en silencio. 5 tests.
- **Seis skins** en `skins/`, también metidas en el ejecutable (unos KB) para que nunca falten: Cristal, Terminal,
  Columnas, Synthwave, Nórdica y Papel. Las del usuario van en `%APPDATA%\Rust Explorer\skins`.
- **Recarga en caliente** con `notify` sobre la carpeta de la skin activa, 150 ms después del último cambio. Si
  el TOML está mal, se queda la skin anterior y se avisa.
- **Distribuciones**: clásica, columnas (Miller: superior | actual | contenido o vista previa) y minimal.
- **Fuentes** de la skin leídas de `C:\Windows\Fonts` (no se redistribuyen) o de la carpeta de la skin.
- **Iconos ASCII** (Terminal), **efecto CRT** ligero pintado con egui (líneas de barrido y viñeta, sin shader) y
  **teclas de Vim** (h/j/k/l, g/G, `/`, `:`).
- **Selector de skins** con miniaturas dibujadas a partir de los colores y la distribución de cada skin (no
  hacen falta imágenes; si editas la skin, su miniatura cambia).
- **Ajustes guardados** en `%APPDATA%\Rust Explorer\settings.toml` (skin, Aspecto, ocultos), 1 s después del
  último cambio y con escritura atómica. `--skin <nombre>` prueba una skin sin tocarlos.
- Formato documentado en [SKINS.md](SKINS.md).

Probado: las seis skins en una carpeta temporal (capturas) y el selector.

Medidas (mediana): primer fotograma 111–114 ms, 50.000 archivos completos en 200 ms, RAM 81–85 MB. Cargar la
skin al arrancar cuesta menos de 1 ms.

## Comprimidos (petición añadida) — resultado

- **Sin descompresor propio**: se usa `C:\Windows\System32\tar.exe`, que viene con Windows (bsdtar + libarchive) y
  lee RAR y RAR5, ZIP, 7z, TAR con gzip/bzip2/xz/zstd, ISO y CAB, y crea ZIP. La librería oficial de RAR tiene
  una licencia no libre; esta vía añade 0 KB al ejecutable. libarchive no escribe fuera del destino (`..`).
- **Doble clic** en un RAR/ZIP/7z/TAR: se extrae a una copia temporal (`%TEMP%\Rust Explorer\comprimidos`) y se
  navega a ella, con un aviso y el botón «Extraer todo». La segunda vez se abre al instante; las copias de más de
  un día se borran solas al arrancar (son copias de la app, no archivos tuyos).
- **Extraer en «nombre»** (clic derecho): siempre en una carpeta nueva, nunca sobrescribe. Con progreso,
  cancelación y Ctrl+Z (la carpeta va a la papelera). Si falla a medias, lo extraído va a la papelera.
- **Comprimir en archivo ZIP** (clic derecho).
- Tests: ZIP de ida y vuelta con nombres con ñ y tildes, un **RAR construido byte a byte** (no hay herramienta
  libre para crear RAR) y un archivo roto. RAR con contraseña: todavía no.

## Fase 5 — resultado

- **Menú del clic derecho propio** al estilo de Windows 11 (abrir, abrir en pestaña, abrir con, cortar, copiar,
  copiar como ruta, renombrar, eliminar, extraer, comprimir, propiedades) y, al final, **«Más opciones»**: el
  menú clásico de Windows con lo que añaden otros programas. Los submenús que rellenan otros programas («Enviar
  a») funcionan porque se reenvían sus mensajes mientras el menú está abierto (subclase temporal de la ventana).
- **Abrir con…** y **Propiedades** (también de varios elementos) con los diálogos de Windows.
- **Integración opcional** en Aspecto → «Integración con Windows», desactivada por defecto y solo en
  `HKEY_CURRENT_USER` (sin administrador):
  - «Abrir con Rust Explorer» en el clic derecho de carpetas, unidades y fondo de carpeta.
  - Abrir las carpetas con Rust Explorer (guarda el valor anterior y lo restaura tal cual).
  - Win+E abre Rust Explorer (misma clave que usan otros exploradores; no se toca si ya la usa otro programa).
  - `rust-explorer.exe --unregister` lo quita todo; el desinstalador lo ejecuta.
- Tests de la integración en una clave de prueba (`HKCU\Software\Rust Explorer Test`, borrada al acabar), nunca
  en `Software\Classes`. **Sin probar en tu sistema real**: necesita tu permiso.

Medidas (5 ejecuciones): primer fotograma en 114–115 ms, 50.000 archivos listados en 198 ms y 80–83 MB
de RAM, igual que en la Fase 4. Unas medidas previas salieron inestables (230–740 ms) también con el
código de la Fase 4: era el equipo, no el código.

## Modo de dibujo compatible

El 17/12/2026, tras una suspensión del portátil, OpenGL dejó de pintar: la ventana salía en blanco con
**cualquier** versión de la app (también la de la Fase 4), mientras que wgpu/DirectX pintaba bien. No es
un fallo del código, pero un usuario no podría hacer nada. Por eso el ejecutable lleva ahora los dos
motores: OpenGL por defecto (los números de arriba) y wgpu con `--compatible`, con el acceso «Rust
Explorer (modo compatible)» del menú Inicio o con Aspecto → «Modo de dibujo compatible» (se recuerda).
Coste: el .exe pasa de 10,6 a 17,5 MB; la RAM y el arranque con OpenGL no cambian porque wgpu no se
inicia si no se usa.
