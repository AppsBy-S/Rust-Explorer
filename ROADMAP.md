# Rust Explorer — Hoja de ruta

| Fase | Contenido | Estado |
|---|---|---|
| 0 | Plan: arquitectura, framework, carpetas, formato de skin | ✅ Aprobada ([PLAN.md](PLAN.md)) |
| 1 | Esqueleto rápido: ventana con vidrio, panel lateral, migas de pan, vista de detalles virtualizada, navegación, barra de estado | ✅ Terminada (ver abajo) |
| 2 | Operaciones de archivos: copiar/cortar/pegar, renombrar, papelera, cola en segundo plano, arrastrar y soltar, deshacer | ⚪ Pendiente |
| 3 | Comodidad: pestañas, vistas, miniaturas, vista previa, búsqueda, ocultos, atajos, vigilancia en vivo | ⚪ Pendiente |
| 4 | Skins: formato, recarga en caliente, distribuciones clasica/columnas/minimal, 6 skins incluidas, `SKINS.md` | ⚪ Pendiente |
| 5 | Integración con Windows (opcional y reversible): menú nativo, abrir con, propiedades, Win+E | ⚪ Pendiente |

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
