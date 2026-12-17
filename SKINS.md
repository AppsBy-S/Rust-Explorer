# Skins de Rust Explorer

Una skin cambia los colores, la letra, los iconos, los efectos, los atajos y la
**distribución** de la ventana. Cada skin es una carpeta con un archivo `skin.toml`
(y, si quieres, sus propias fuentes).

## Dónde van

| Carpeta | Para qué |
|---|---|
| `%APPDATA%\Rust Explorer\skins\` | Tus skins. Botón **Aspecto → Cambiar… → Abrir la carpeta de mis skins**. |
| `skins\` junto a `rust-explorer.exe` | Las seis que trae la app (también van dentro del ejecutable, por si se borran). |

Una skin tuya con el mismo nombre de carpeta que una incluida la sustituye. Así
puedes retocar `cristal` sin tocar la original.

## Hacer una skin en dos minutos

1. Abre la carpeta de tus skins y crea una carpeta, por ejemplo `mi-skin`.
2. Dentro, crea `skin.toml` con esto:

   ```toml
   format = 1

   [meta]
   name = "Mi skin"
   description = "Cristal con acento naranja"
   extends = "cristal"

   [colors.oscuro]
   accent = "#FF8A3D"
   selection = "#FF8A3D40"
   ```

3. Elígela en **Aspecto → Cambiar…**. Cada vez que guardes el archivo, la app la
   vuelve a cargar sola, sin reiniciar.

Si el archivo tiene un error, la app **mantiene la skin anterior** y te dice la
línea y la columna del fallo. Las claves mal escritas también cuentan como error,
para que no se ignoren sin avisar.

Para probar una skin sin cambiar tus ajustes guardados:

```powershell
rust-explorer.exe --skin mi-skin
```

## Herencia

`extends = "otra"` toma todo de la skin `otra` y aplica encima lo que escribas.
Lo que no aparece en ninguna de las dos toma el valor por defecto, que es el de
Cristal. La sección `[meta]` no se hereda, porque el nombre y la descripción son
de cada skin. Se admiten hasta 8 niveles y la app detecta los bucles (a hereda de
b y b de a).

La recarga en caliente vigila solo la carpeta de la skin activa. Si cambias la
skin de la que hereda, vuelve a elegir la tuya para verlo.

## Referencia completa

Todas las claves son opcionales. Este es `skins/cristal/skin.toml`, con todos
los valores por defecto:

```toml
format = 1                    # versión del formato (esta app entiende la 1)

[meta]
name = "Cristal"
author = "AppsBy-S"
description = "Vidrio translúcido al estilo Windows 11"
extends = ""                  # carpeta de la skin de la que hereda

[layout]
kind = "clasica"              # clasica | columnas | minimal
command_bar = true            # barra Nuevo/Cortar/Copiar…
sidebar = true                # panel lateral
sidebar_width = 230           # ancho inicial (160–420)
preview_pane = false          # panel de vista previa abierto al empezar
status_bar = true
row_height = 28               # alto de fila (18–64)
default_view = "detalles"     # detalles | lista | iconos

[window]
material = "mica"             # mica | mica_alt | acrylic | solido
theme = "sistema"             # sistema | claro | oscuro
tint_opacity = 0.35           # 0 transparente … 1 opaco

[fonts]
# Lista por preferencia: se usa la primera que exista.
# Un nombre suelto se busca en C:\Windows\Fonts. Una ruta con barras
# ("fonts/MiFuente.ttf") es relativa a la carpeta de la skin.
ui = ["SegUIVar.ttf", "segoeui.ttf"]
mono = ["CascadiaMono.ttf", "consola.ttf"]

[colors.oscuro]               # paleta del modo oscuro
tint = "#1C1F26"              # color sobre el material (con la opacidad del tinte)
text = "#ECECEF"
text_dim = "#9A9CA5"          # texto secundario
accent = "#4CC2FF"
selection = "#4CC2FF38"       # #RRGGBBAA: los dos últimos dígitos son la opacidad
hover = "#FFFFFF12"
panel = "#FFFFFF09"           # panel lateral, barra de direcciones
border = "#FFFFFF16"
popup = "#2A2D35"             # ventanas y menús (opaco)

[colors.claro]                # mismas claves para el modo claro
tint = "#F3F4F8"
text = "#1B1B1F"
text_dim = "#5F626B"
accent = "#0067C0"
selection = "#0067C02A"
hover = "#0000000D"
panel = "#FFFFFF55"
border = "#00000014"
popup = "#FBFBFD"

[shape]
radius = 6                    # esquinas (0 = cuadradas)

[icons]
set = "rx"                    # rx (SVG propios) | ascii (DIR, IMG, </>…)

[icons.colors]                # color de cada familia de archivo
folder = "#F5C04A"
image = "#3DDC97"
video = "#B48CFF"
audio = "#FF7AB6"
code = "#4CC2FF"
document = "#6FA8FF"
spreadsheet = "#34C77B"
presentation = "#FF8A5B"
pdf = "#FF5A5A"
text = "#A0A4AE"
archive = "#FFA94D"
executable = "#8E9BFF"
shortcut = "#4CC2FF"
generic = "#A0A4AE"

[effects]
animations = true
animation_ms = 120            # se limita a 150 ms
crt = { enabled = false, scanlines = 0.18, vignette = 0.35 }

[keys]
preset = "estandar"           # estandar | vim
```

## Distribuciones

| `kind` | Qué es |
|---|---|
| `clasica` | La del Explorador de Windows 11: panel lateral, barra de comandos, lista y barra de estado. |
| `columnas` | Columnas de Miller: carpeta superior, carpeta actual y contenido de lo seleccionado (o su vista previa si es un archivo). |
| `minimal` | Solo la barra de direcciones y la lista. Sin panel lateral ni barra de comandos: todo con el teclado. |

Las tres son código Rust con parámetros. Un lenguaje de maquetación libre en
TOML sería un proyecto aparte (ver `PLAN.md`, punto 11).

## Teclas de Vim (`preset = "vim"`)

| Tecla | Acción |
|---|---|
| `j` / `k` | Bajar / subir |
| `h` | Carpeta superior |
| `l` | Entrar en la carpeta seleccionada |
| `g` / `G` | Primero / último |
| `/` | Buscar |
| `:` | Escribir una ruta |

Los atajos normales (Ctrl+C, F2, Supr…) siguen funcionando. Con este preset,
"escribir para saltar al nombre" se desactiva, porque las letras son órdenes.

## Las seis skins incluidas

| Skin | Distribución | Qué tiene |
|---|---|---|
| Cristal | clásica | Mica, tema del sistema. La de por defecto. |
| Terminal | clásica | Verde fósforo, letra monoespaciada, iconos de texto, CRT opcional. |
| Columnas | columnas | Cristal con columnas de Miller y teclas de Vim (hereda de Cristal). |
| Synthwave | clásica | Neón rosa y cian sobre acrílico violeta. |
| Nórdica | minimal | Paleta Nord, clara u oscura según el sistema. |
| Papel | clásica | Tinta sobre papel crema, letra Georgia, sin transparencias. |
