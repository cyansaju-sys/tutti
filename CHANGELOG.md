# Novedades

Cada versión lleva su sección `## Nombre (x.y.z)` (el nombre es opcional) con frases pensadas para quien usa la app. Tutti las muestra una vez, la primera vez que se abre tras actualizar.

## Tutti Saxofón (1.6.0)

### Tutti en Rust

- **Reescrito desde cero:** Tutti deja Electron y ahora es una app nativa. Tus ajustes se conservan.
- **Actualizaciones:** cuando haya una versión nueva aparece un botón en la barra de título. Como AppImage o instalada en Windows se descarga, se comprueba y la app se reinicia sola; si no, se abre la página de la versión.
- **Lo de siempre:** explorador, editor, terminales, git, servidores MCP y la carpeta `.tutti` de cada proyecto.

### Modo agentes

- **Chat con Claude, Codex y Copilot** junto al editor, con permisos, preguntas, planes, modelo, esfuerzo y modo. Para Copilot hace falta su CLI con la sesión iniciada (`copilot login`).
- **Menciones y comandos:** `@` y `#` añaden contexto del proyecto y `/` abre los comandos del agente.
- **Preguntas al margen (`/btw`):** con Claude, pregunta algo en un panel al lado sin interrumpir la respuesta ni guardarlo en la conversación.
- **Imágenes:** adjúntalas desde el menú **+** o pégalas en la caja del chat.
- **Historial en la columna de chats:** vuelve a una conversación de Claude o de Codex donde la dejaste.
- **Barra flotante:** abre Archivos, Cambios y la terminal, y se puede mover.

### GitHub Copilot

- **Sugerencias al escribir código** en el editor, tras iniciar sesión con tu cuenta de GitHub, también con el plan gratuito.
- **Consumo:** lo gastado de Copilot aparece junto al de los demás agentes.

### Antes de actualizar

- **El chat necesita las CLI instaladas:** esta versión ya no trae Claude ni Codex dentro; usa los que tengas en tu equipo.

### Todavía no está

- El dictado por voz de la versión 1.5 aún no se ha traído.
