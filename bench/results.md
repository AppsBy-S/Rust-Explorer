# Resultados del benchmark

Generado por `cargo xtask bench`. Tiempos desde que Windows crea el proceso. "RAM privada" es el conjunto de trabajo privado (la columna Memoria del Administrador de tareas).

## 2026-12-17 — Fase 1: esqueleto (OpenGL/glow)

Ejecuciones: 10 por carpeta (más 1 de calentamiento). Ejecutable: 7.9 MB.

| Archivos | 1.er fotograma ms (mediana / p95) | 1.er contenido ms | Listado completo ms | RAM privada MB | Conjunto de trabajo MB |
|---|---|---|---|---|---|
| 100 | 107 / 114 | 107 / 114 | 107 / 114 | 80.4 / 80.8 | 151.1 |
| 5000 | 108 / 111 | 146 / 157 | 149 / 157 | 81.4 / 82.0 | 152.0 |
| 50000 | 107 / 114 | 185 / 199 | 185 / 199 | 83.8 / 84.4 | 151.4 |

### Notas de la Fase 1

- **Desglose de la RAM** (carpeta de 100 archivos): 1,2 MB al entrar en `main()`, unos 64 MB nada más
  crear el contexto OpenGL (antes de que la app dibuje nada) y unos 80 MB al final. Es decir, unos
  **60 MB son del driver de OpenGL de NVIDIA** y unos 20 MB son de la app. Quitar la fuente Segoe o el
  efecto Mica apenas cambia 1 MB.
- **Comparación con wgpu** (mismo código, `--features wgpu`, 5 ejecuciones con 50.000 archivos):
  primer fotograma entre 1.257 y 3.636 ms, y 129–139 MB de RAM privada. OpenGL es unas 12 veces más
  rápido al arrancar y usa unos 50 MB menos.
- Equipo de medida: portátil con NVIDIA GeForce RTX 3070 Laptop + Intel UHD, Windows 11.

## 2026-12-17 — Fase 2

Ejecuciones: 5 por carpeta (más 1 de calentamiento). Ejecutable: 8.2 MB.

| Archivos | 1.er fotograma ms (mediana / p95) | 1.er contenido ms | Listado completo ms | RAM privada MB | Conjunto de trabajo MB |
|---|---|---|---|---|---|
| 100 | 110 / 118 | 110 / 118 | 110 / 118 | 80.8 / 81.0 | 151.6 |
| 5000 | 107 / 108 | 147 / 150 | 147 / 150 | 81.6 / 81.6 | 152.3 |
| 50000 | 106 / 107 | 187 / 190 | 187 / 190 | 83.5 / 83.9 | 151.3 |

## 2026-12-17 — Fase 3 (pestañas, vistas, miniaturas, vista previa, búsqueda, vigilancia)

Ejecuciones: 10 por carpeta (más 1 de calentamiento). Ejecutable: 8.6 MB.

| Archivos | 1.er fotograma ms (mediana / p95) | 1.er contenido ms | Listado completo ms | RAM privada MB | Conjunto de trabajo MB |
|---|---|---|---|---|---|
| 100 | 109 / 112 | 109 / 112 | 109 / 112 | 81.0 / 81.7 | 152.0 |
| 5000 | 108 / 115 | 109 / 146 | 152 / 158 | 81.8 / 82.4 | 152.8 |
| 50000 | 114 / 120 | 114 / 199 | 198 / 199 | 84.3 / 84.8 | 154.8 |

## 2026-12-17 — Fase 4 (skins y distribuciones)

Ejecuciones: 10 por carpeta (más 1 de calentamiento). Ejecutable: 9.4 MB.

| Archivos | 1.er fotograma ms (mediana / p95) | 1.er contenido ms | Listado completo ms | RAM privada MB | Conjunto de trabajo MB |
|---|---|---|---|---|---|
| 100 | 111 / 118 | 111 / 118 | 111 / 118 | 81.5 / 81.7 | 153.0 |
| 5000 | 113 / 119 | 113 / 119 | 158 / 162 | 82.1 / 83.0 | 153.6 |
| 50000 | 114 / 120 | 120 / 190 | 200 / 204 | 84.5 / 85.3 | 155.4 |

## 2026-12-17 — sin etiqueta

Ejecuciones: 10 por carpeta (más 1 de calentamiento). Ejecutable: 9.8 MB.

| Archivos | 1.er fotograma ms (mediana / p95) | 1.er contenido ms | Listado completo ms | RAM privada MB | Conjunto de trabajo MB |
|---|---|---|---|---|---|
| 100 | 256 / 756 | 256 / 756 | 256 / 756 | 80.0 / 80.5 | 151.7 |
| 5000 | 705 / 749 | 718 / 776 | 743 / 792 | 79.8 / 80.7 | 151.5 |
| 50000 | 244 / 761 | 301 / 761 | 326 / 840 | 83.2 / 83.6 | 155.0 |

## 2026-12-17 — sin etiqueta

Ejecuciones: 10 por carpeta (más 1 de calentamiento). Ejecutable: 9.8 MB.

| Archivos | 1.er fotograma ms (mediana / p95) | 1.er contenido ms | Listado completo ms | RAM privada MB | Conjunto de trabajo MB |
|---|---|---|---|---|---|
| 100 | 264 / 751 | 264 / 751 | 264 / 751 | 79.6 / 80.2 | 151.4 |
| 5000 | 733 / 752 | 733 / 783 | 774 / 798 | 80.1 / 80.6 | 151.9 |
| 50000 | 244 / 772 | 298 / 798 | 328 / 854 | 83.3 / 83.6 | 154.9 |

## 2026-12-17 — sin etiqueta

Ejecuciones: 10 por carpeta (más 1 de calentamiento). Ejecutable: 9.8 MB.

| Archivos | 1.er fotograma ms (mediana / p95) | 1.er contenido ms | Listado completo ms | RAM privada MB | Conjunto de trabajo MB |
|---|---|---|---|---|---|
| 100 | 231 / 748 | 231 / 748 | 231 / 748 | 80.0 / 80.4 | 151.7 |
| 5000 | 739 / 772 | 739 / 799 | 777 / 817 | 80.2 / 80.9 | 151.9 |
| 50000 | 257 / 746 | 325 / 819 | 356 / 825 | 82.9 / 83.9 | 154.3 |

## 2026-12-17 — Fase 5, comprimidos y dos motores de dibujo

Ejecuciones: 5 por carpeta (más 1 de calentamiento). Ejecutable: 16.7 MB.

| Archivos | 1.er fotograma ms (mediana / p95) | 1.er contenido ms | Listado completo ms | RAM privada MB | Conjunto de trabajo MB |
|---|---|---|---|---|---|
| 100 | 115 / 161 | 115 / 161 | 141 / 161 | 80.6 / 81.1 | 152.6 |
| 5000 | 114 / 199 | 114 / 199 | 156 / 254 | 80.5 / 81.7 | 152.5 |
| 50000 | 115 / 122 | 115 / 122 | 198 / 207 | 83.4 / 83.5 | 155.4 |
