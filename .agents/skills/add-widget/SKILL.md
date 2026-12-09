---
name: add-widget
description: Crear una vista o zona nueva de la interfaz de Tutti en src/widgets y conectarla con la ventana.
---

# Añadir un widget

## Dónde

La lógica va en `src/functions/` (sin `egui`) y el dibujo en `src/widgets/`. Elige el grupo:

- `widgets/layout/`: armazón de la ventana (barras, paneles, menús, pantallas de inicio).
- `widgets/editor/`: zonas con archivos (editor, explorador, búsqueda, terminal).
- `widgets/features/`: vistas de una funcionalidad (chat, git, agentes, ajustes…).

## Pasos

1. Crea `src/widgets/<grupo>/<nombre>/mod.rs` (o `<nombre>.rs` si es pequeño) con `//!` en español y `pub mod <nombre>;` en el `mod.rs` del grupo (orden alfabético).
2. Colores desde los roles de `ui/theme.rs` (`TEXT.get()`, `LINE.get()`…) o `theme::overlay`; reutiliza `ui/` (diálogos, campos, glifos) antes de crear piezas.
3. Textos con `t(...)`: mira la skill `add-text`.
4. El widget **no actúa por su cuenta**: devuelve eventos o acciones y `src/app/` los recoge y reparte. Conéctalo en `src/app/mod.rs` (estado y `draw`) y, según el caso, en `chat.rs`, `git.rs`, `project.rs`, `window.rs` o `layout.rs`.
5. Nada bloquea el hilo de la interfaz: git remoto, CLI de agentes y similares van en un hilo aparte.
6. Pruebas: skill `add-test`. Al final, skill `check`.
