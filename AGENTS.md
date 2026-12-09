# Tutti

Editor de escritorio para trabajar con agentes de código: explorador, editor, terminales, git, servidores MCP y la carpeta `.tutti` de cada proyecto. Es la reescritura en Rust (edición 2024, `eframe`/`egui`) de una app anterior en Electron.

## Comandos

| Para | Comando |
| --- | --- |
| Ejecutar | `cargo run` |
| Ejecutar y relanzar al guardar | `cargo dev` (necesita `cargo-watch`) |
| Recarga en caliente | `dx serve --hot-patch --features hot` |
| Pruebas | `cargo test` |
| Formato | `cargo fmt` |
| Lint | `cargo clippy --all-targets` |
| Compilación final | `cargo build --release` |

Antes de dar un cambio por terminado, pasa `cargo fmt` y `cargo test`, y no añadas avisos nuevos de clippy.

## Estructura

- `src/app/`: la ventana. `mod.rs` guarda el estado y el dibujo; `chat.rs`, `git.rs`, `project.rs`, `window.rs` y `layout.rs` reparten los eventos y conectan los widgets entre sí.
- `src/functions/`: la lógica, sin `egui`. Agrupada por tema:
  - `system/`: ajustes, sesión, navegación, empaquetado, actualizaciones, procesos, voz.
  - `editor/`: archivos, resaltado, LSP, búsqueda, markdown, problemas.
  - `ai/`: agentes, puente, Copilot, consumo, historial de sesiones.
  - `chat/`, `git/`, `mcp/`, `orchestra/`, `tutti/`: cada uno su dominio.
- `src/widgets/`: cada zona o vista de la interfaz, agrupada así:
  - `layout/`: armazón de la ventana (sidebar, footer, titlebar, panes, menú, splash, welcome).
  - `editor/`: zonas con archivos (editor, explorador, búsqueda, quick open, terminal, markdown).
  - `features/`: vistas por funcionalidad (chat, git, agentes, ajustes, tutti, powers, usage…).
- `src/ui/`: piezas visuales compartidas (tema, paleta, diálogos, campos, iconos).
- `src/i18n/`: los textos de la interfaz.
- `bridge/`: puente en Node con los SDK de los agentes (`npm install --omit=optional` dentro). Lo llama `src/functions/bridge.rs` con un JSON por línea.
- `tests/`: las pruebas, con la misma estructura que `src/`.
- `.agents/`: skills y guías para agentes (`check`, `add-text`, `add-widget`, `add-test`, `changelog`).
- `assets/`: iconos, fuentes y logos de agentes, con sus licencias y avisos.
- `legacy/`: la app Electron anterior. No está en git y puede faltar en tu copia. Sirve de referencia; no la modifiques.

## Convenciones

### Cómo trabajar

- No uses carpetas temporales para preparar cambios: escribe directamente en los archivos del proyecto. Nada de copias en `/tmp`, borradores ni scripts intermedios que luego se copian encima.

### Código

- Comentarios, documentación de módulo (`//!`) y mensajes de commit en español; identificadores y nombres de pruebas en inglés.
- Los commits siguen el formato `feat:`, `chore:`, etc.
- Las pruebas van en `tests/`, con la misma ruta que su módulo en `src/` (`src/functions/git/diff.rs` → `tests/functions/git/diff.rs`). El módulo las incluye al final con `#[cfg(test)]`, `#[path = "…"]` y `mod tests;`, así acceden también a lo privado. No pongas archivos `.rs` sueltos en la raíz de `tests/`: Cargo los compilaría como pruebas de integración.
- La lógica va en `functions/` y el dibujo en `widgets/`. Los widgets comunican lo ocurrido con eventos o acciones que `app.rs` recoge y reparte.

### Interfaz

- La referencia de comportamiento y aspecto es la app anterior: antes de inventar algo, mira cómo lo hacía.
- Ningún texto visible va escrito en el código: usa `t("clave")` o `tv("clave", &[("nombre", valor)])` y añade la clave en `src/i18n/locales/es.json` y `en.json`. Las pruebas fallan si falta en alguno.
- Los colores salen de los roles de `ui/theme.rs` (`TEXT.get()`, `LINE.get()`…) o de `theme::overlay`, para que funcionen en claro y oscuro.
- Reutiliza lo que ya hay en `ui/` (diálogos, campos, glifos) antes de crear otro.

### Procesos y archivos

- El hilo de la interfaz no se bloquea: git contra el remoto, las CLI de los agentes, las pruebas de MCP y similares van en un hilo aparte.
- `settings.json` se comparte con la app anterior: conserva su formato y las claves que no toques. Puede contener claves de MCP, así que solo debe leerlo su dueño.
- La configuración vive en `TUTTI_CONFIG_DIR` o, si no está definida, en `$XDG_CONFIG_HOME/tutti` (`~/.config/tutti`).
- En los archivos del usuario se toca solo lo imprescindible. En un `AGENTS.md`, Tutti solo escribe entre `<!-- tutti:start -->` y `<!-- tutti:end -->`.
- Las operaciones del explorador nunca pisan algo que exista, y borrar manda a la papelera.
