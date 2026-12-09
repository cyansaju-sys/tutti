---
name: add-test
description: Escribir una prueba en Tutti con la ruta en tests/ y el enlace #[path] correctos.
---

# Añadir una prueba

Las pruebas van en `tests/`, con **la misma ruta que su módulo** en `src/`:

`src/functions/git/diff.rs` → `tests/functions/git/diff.rs`
`src/functions/editor/complete.rs` → `tests/functions/editor/complete.rs`

1. Crea el archivo de pruebas. Empieza con `use super::*;` (acceden también a lo privado).
2. Al final del módulo de `src/`, enlázalo. La ruta sube hasta la raíz según la profundidad del archivo:

   ```rust
   #[cfg(test)]
   #[path = "../../../tests/functions/editor/complete.rs"]
   mod tests;
   ```

   (Para `src/functions/editor/complete.rs` son tres `../`: una por cada carpeta, `editor`, `functions` y `src`.)
3. Nombres de pruebas en inglés. No dependas del idioma ni de la máquina.
4. **Nunca** pongas `.rs` sueltos en la raíz de `tests/`: Cargo los compilaría como pruebas de integración.
5. `cargo test`.
