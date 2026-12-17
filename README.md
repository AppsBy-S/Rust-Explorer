# Rust Explorer

Explorador de archivos para Windows 11 escrito en Rust: rápido, ligero, con estética de vidrio
translúcido, iconos propios y un sistema de skins que puede cambiar la distribución.

> Estado: Fase 0 (planificación). Todavía no hay código. Ver [PLAN.md](PLAN.md) y [ROADMAP.md](ROADMAP.md).

## Requisitos

- Windows 11
- Rust estable con toolchain MSVC (`stable-x86_64-pc-windows-msvc`)

## Compilar, ejecutar y medir

Se completará en la Fase 1:

```powershell
cargo run --release -p rx-app
cargo test --workspace
cargo xtask bench
```

## Privacidad

Sin telemetría ni conexiones de red propias.
