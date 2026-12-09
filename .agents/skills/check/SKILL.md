---
name: check
description: Comprobaciones obligatorias antes de dar un cambio por terminado en Tutti (formato, pruebas y clippy).
---

# Comprobar antes de terminar

1. `cargo fmt`
2. `cargo test` (todas deben pasar; las pruebas de i18n fallan si una clave falta en `es.json` o `en.json`).
3. `cargo clippy --all-targets`: no puede haber avisos nuevos respecto a antes del cambio. Cuenta los avisos con `cargo clippy --all-targets 2>&1 | grep -c "^warning"` antes y después.
4. Si el cambio lo ve quien usa la app, mira la skill `changelog`.

Informa de lo que falle con su salida; no des por hecho que pasa.
